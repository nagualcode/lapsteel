//! Standalone application entry point for Kauaitar.

use kauaitar::Plugin;

fn main() {
    truce_standalone::run::<Plugin>();
}
