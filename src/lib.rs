//! Kauaitar: a Hawaiian lap steel guitar, modelled from the bar down. The
//! DSP lives in [`dsp`], one file per physical stage; this file maps
//! parameters and MIDI.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod denormals;
pub mod dsp;
pub mod params;
pub mod presets;
pub mod ui;

use dsp::NS;
use dsp::engine::{Controls, Engine};
use params::{KauaitarParams, UiShared, store_f32};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use truce::prelude::*;
use truce_core::bus::{BusLayout, ChannelConfig};
use truce_egui::EguiEditor;

const MAX_CHUNK: usize = 512;
/// Seeds the human touch: which way this guitar's player errs.
pub const SERIAL: u32 = 1932;
/// Keys of one chord that can be sorted before they are picked.
const CHORD: usize = 32;

pub struct KauaitarState {
    engine: Option<Engine>,
    left: Vec<f32>,
    right: Vec<f32>,
    last_epoch: u32,
    /// The volume pedal as last sent over MIDI (CC 11, CC 2). Some hosts
    /// open with every controller at zero: a pedal that has never said
    /// anything else is a pedal nobody has touched.
    expression: Option<f32>,
    tail: u32,
}

impl Default for KauaitarState {
    fn default() -> Self {
        Self { engine: None, left: vec![0.0; MAX_CHUNK], right: vec![0.0; MAX_CHUNK], last_epoch: 0, expression: None, tail: 0 }
    }
}

pub struct Kauaitar;

/// Key, velocity and channel of a note-on of either MIDI.
fn note_on(body: &EventBody) -> Option<(u8, f32, u8)> {
    match *body {
        EventBody::NoteOn { note, velocity, channel, .. } if velocity > 0 => Some((note, f32::from(velocity) / 127.0, channel)),
        EventBody::NoteOn2 { note, velocity, channel, .. } => Some((note, (f32::from(velocity) / 65535.0).max(0.008), channel)),
        _ => None,
    }
}

fn unit32(v: u32) -> f32 {
    (f64::from(v) / f64::from(u32::MAX)) as f32
}

fn bend32(v: u32) -> f32 {
    ((f64::from(v) - 2_147_483_648.0) / 2_147_483_648.0) as f32
}

impl Kauaitar {
    /// Everything but note-ons. Returns true on a panic request.
    fn handle_event(state: &mut KauaitarState, c: &Controls, body: &EventBody) -> bool {
        let engine = state.engine.as_mut().expect("engine");
        let mpe = c.hands.mpe;
        match *body {
            EventBody::NoteOn { note, channel, .. } | EventBody::NoteOff { note, channel, .. } | EventBody::NoteOff2 { note, channel, .. } => engine.note_off(note, channel, c),
            EventBody::PitchBend { channel, value, .. } => engine.player.set_bend(channel, (f32::from(value) - 8192.0) / 8192.0, mpe),
            EventBody::PitchBend2 { channel, value, .. } => engine.player.set_bend(channel, bend32(value), mpe),
            EventBody::PerNotePitchBend { note, value, .. } => engine.player.set_key_bend(note, 48.0 * bend32(value)),
            EventBody::ChannelPressure { channel, pressure, .. } => engine.player.set_pressure(channel, f32::from(pressure) / 127.0, mpe),
            EventBody::ChannelPressure2 { channel, pressure, .. } => engine.player.set_pressure(channel, unit32(pressure), mpe),
            EventBody::Aftertouch { note, pressure, .. } => engine.player.set_key_pressure(note, f32::from(pressure) / 127.0),
            EventBody::PolyPressure2 { note, pressure, .. } => engine.player.set_key_pressure(note, unit32(pressure)),
            EventBody::ControlChange { channel, cc, value, .. } => return Self::controller(state, channel, cc, f32::from(value) / 127.0),
            EventBody::ControlChange2 { channel, cc, value, .. } => return Self::controller(state, channel, cc, unit32(value)),
            _ => {}
        }
        false
    }

    fn controller(state: &mut KauaitarState, channel: u8, cc: u8, v: f32) -> bool {
        let player = &mut state.engine.as_mut().expect("engine").player;
        match cc {
            1 => player.set_wheel(v),
            2 | 11 if v > 0.0 || state.expression.is_some() => state.expression = Some(v),
            64 => player.pedal(v >= 0.5),
            67 => player.set_chime_pedal(v >= 0.5),
            74 => player.set_slide(channel, v),
            120 => return true,
            121 => {
                player.reset_controllers();
                state.expression = None;
            }
            123 => player.all_off(),
            _ => {}
        }
        false
    }

    /// Another preset is another guitar: the old one stops at once.
    fn check_preset(state: &mut KauaitarState, params: &KauaitarParams) {
        let epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
        if epoch != state.last_epoch
            && let Some(e) = state.engine.as_mut()
        {
            e.panic();
        }
        state.last_epoch = epoch;
    }

    fn publish(state: &KauaitarState, pedal: f32, ui: &UiShared) {
        let Some(engine) = state.engine.as_ref() else { return };
        let frets = engine.player.frets();
        let mut held = 0;
        for s in 0..NS {
            store_f32(&ui.level[s], engine.levels[s]);
            store_f32(&ui.fret[s], frets[s].0);
            held |= u32::from(frets[s].1) << s;
        }
        ui.held.store(held, Ordering::Relaxed);
        store_f32(&ui.roll, engine.player.roll * 1000.0);
        ui.sustain.store(u32::from(engine.player.pedal_down()), Ordering::Relaxed);
        store_f32(&ui.pedal, pedal);
    }
}

impl PluginLogic for Kauaitar {
    type Params = KauaitarParams;
    type DspState = KauaitarState;

    fn bus_layouts() -> Vec<BusLayout> {
        vec![BusLayout::new().with_output("Main", ChannelConfig::Stereo)]
    }

    fn reset(state: &mut Self::DspState, params: &Self::Params, config: &AudioConfig) {
        let rebuild = state.engine.as_ref().is_none_or(|e| (e.host_rate() - config.sample_rate).abs() > 0.5);
        if rebuild {
            state.engine = Some(Engine::new(config.sample_rate, SERIAL));
        } else if let Some(e) = state.engine.as_mut() {
            e.panic();
        }
        state.expression = None;
        state.last_epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
        state.tail = (config.sample_rate * 6.0) as u32;
    }

    fn latency(state: &Self::DspState) -> u32 {
        state.engine.as_ref().map_or(0, |e| e.latency().round() as u32)
    }

    fn tail(state: &Self::DspState) -> u32 {
        state.tail
    }

    fn process(state: &mut Self::DspState, params: &Self::Params, buffer: &mut AudioBuffer, events: &EventList, _context: &mut ProcessContext) -> ProcessStatus {
        let _ftz = denormals::NoDenormals::new();
        let n = buffer.num_samples();
        if n == 0 || state.engine.is_none() {
            return ProcessStatus::Normal;
        }
        Self::check_preset(state, params);
        let mut c = params.controls();
        let pedal = c.pedal;
        c.pedal = pedal * state.expression.unwrap_or(1.0);
        let n_out = buffer.num_output_channels();
        let mut ev = 0;
        let mut done = 0;
        while done < n {
            while let Some(e) = events.get(ev) {
                let at = e.sample_offset;
                if at as usize > done {
                    break;
                }
                // Keys on the same sample are one chord, picked from the low
                // strings up in whatever order the host lists them.
                let mut chord = [(0u8, 0.0f32, 0u8); CHORD];
                let mut k = 0;
                while k < CHORD
                    && let Some(key) = events.get(ev).filter(|x| x.sample_offset == at).and_then(|x| note_on(&x.body))
                {
                    chord[k] = key;
                    k += 1;
                    ev += 1;
                }
                if k > 0 {
                    chord[..k].sort_unstable_by_key(|x| x.0);
                    let engine = state.engine.as_mut().expect("engine");
                    for &(key, vel, chan) in &chord[..k] {
                        engine.note_on(key, vel, chan, &c);
                    }
                    continue;
                }
                if Self::handle_event(state, &c, &e.body) {
                    state.engine.as_mut().expect("engine").panic();
                }
                c.pedal = pedal * state.expression.unwrap_or(1.0);
                ev += 1;
            }
            let next = events.get(ev).map_or(n, |e| (e.sample_offset as usize).min(n));
            let end = next.max(done + 1).min(done + MAX_CHUNK).min(n);
            let len = end - done;
            let engine = state.engine.as_mut().expect("engine");
            engine.process(&c, &mut state.left[..len], &mut state.right[..len]);
            if n_out >= 2 {
                buffer.output(0)[done..end].copy_from_slice(&state.left[..len]);
                buffer.output(1)[done..end].copy_from_slice(&state.right[..len]);
            } else if n_out == 1 {
                for (o, (l, r)) in buffer.output(0)[done..end].iter_mut().zip(state.left[..len].iter().zip(&state.right[..len])) {
                    *o = 0.5 * (l + r);
                }
            }
            done = end;
        }
        Self::publish(state, c.pedal, &params.ui);
        ProcessStatus::Normal
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        EguiEditor::with_ui(params.clone(), (ui::WINDOW_W, ui::WINDOW_H), ui::Window::new(params))
            .with_visuals(ui::visuals())
            .resizable(true)
            .min_size((ui::MIN_W, ui::MIN_H))
            .max_size((ui::MAX_W, ui::MAX_H))
            .into_editor()
    }
}

truce::plugin! {
    logic: Kauaitar,
    params: KauaitarParams,
}

// Makes the allocation gate real under `--features rt-paranoid`; expands to
// nothing in shipped builds.
truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests;
