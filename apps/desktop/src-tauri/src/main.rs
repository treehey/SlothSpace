//! Native entry point for the SlothSpace desktop application.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    slothspace_lib::run();
}
