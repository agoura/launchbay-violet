//! LBTest: the LaunchBay Violet fixture app.
//!
//! Displays its version on screen, writes a marker file containing its
//! version into its own /data on launch, and logs
//! `lbtest: version <v> marker <m>` lines. The version is the const below;
//! the two fixture builds differ only in that const (1.0.0, then 1.0.1).
use violet::{
    faceplate::{self as fp, Typography},
    Canvas, Screen,
};

const VERSION: &str = "1.0.0";
const MARKER: &str = "/data/lbtest.marker";

fn main() {
    let marker = format!("lbtest {VERSION}");
    match std::fs::write(MARKER, &marker) {
        Ok(()) => println!("lbtest: version {VERSION} marker {marker}"),
        Err(e) => println!("lbtest: version {VERSION} marker write failed ({e})"),
    }
    let mut scr = Screen::open().expect("display");
    let mut cv = scr.canvas();
    let events = violet::events().expect("input");
    let f = Typography::load();
    draw(&mut cv, &f);
    scr.show_all(&cv);
    println!("lbtest: version {VERSION} marker {marker}");
    loop {
        let Ok(e) = events.recv() else { return };
        if e.focus_gained() {
            let _ = fp::refresh();
            draw(&mut cv, &f);
            scr.show_all(&cv);
        }
    }
}

fn draw(cv: &mut Canvas, f: &Typography) {
    let g = fp::g();
    let title = fp::t().title;
    f.label(cv, title, "LBTest", 24.0, 120.0, g.ink_1);
    let body = fp::t().body;
    f.label(cv, body, &format!("Version {VERSION}"), 24.0, 120.0 + title.line + 8.0, g.ink_2);
}
