use gallery::prelude::*;

use crate::globals::Globals;

scene_meta! { title: "Screens" }

/// The sizes of some real screens, one for each layout.
const DEVICES: [(&str, (f32, f32)); 3] = [
    ("Phone", (412.0, 915.0)),
    ("Tablet", (800.0, 1280.0)),
    ("Television", (960.0, 540.0)),
];
const RADIOS: [&str; 5] = ["ON", "OFF", "UNAUTHORIZED", "UNSUPPORTED", "UNKNOWN"];

fn device(ctx: &mut SceneCtx) -> (f32, f32) {
    let names = DEVICES.map(|(name, _)| name);
    DEVICES[ctx.select("device", &names, 0).get()].1
}

#[scene]
fn key(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let size = device(ctx);
    let args = args! { appearance: globals.appearance() };
    let _ = ctx.compose_stage(ui, size, "key-screen", args);
}

#[scene]
fn lab(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let size = device(ctx);
    let bluetooth = RADIOS[ctx.select("bluetooth", &RADIOS, 0).get()];
    let near = ctx.toggle("reader near", true).get();
    let args = args! { appearance: globals.appearance(), bluetooth: bluetooth, readerNear: near };
    if ctx
        .compose_stage(ui, size, "lab-screen", args)
        .called("onAsked")
    {
        action("asked for the radios");
    }
}

#[scene]
fn about(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let size = device(ctx);
    let args = args! { appearance: globals.appearance() };
    let _ = ctx.compose_stage(ui, size, "about-screen", args);
}

#[play(key)]
fn the_lock_closes_by_itself(p: &mut Play) -> PlayResult {
    p.click("Unlock")?;
    p.expect("Unlocked").to_exist()?;
    p.idle(9 * 60)?;
    p.expect("Unlocked").to_exist()?;
    p.expect("Locked").within(2 * 60).to_exist()
}

#[play(lab)]
fn a_reader_is_connected_to(p: &mut Play) -> PlayResult {
    p.click("Authenticate")?;
    p.expect("Connecting, try 1 of 3").to_exist()?;
    p.expect("Disconnect").to_exist()
}

#[play(lab)]
fn a_refused_permission_is_asked_for(p: &mut Play) -> PlayResult {
    p.set_knob("bluetooth", "UNAUTHORIZED");
    p.click("Allow Bluetooth")?;
    p.expect_action("asked for the radios")
}

#[play(lab)]
fn bluetooth_switched_off_is_noticed(p: &mut Play) -> PlayResult {
    p.set_knob("reader near", false);
    p.set_knob("bluetooth", "OFF");
    p.expect("Bluetooth: switched off").to_exist()
}

#[play(about)]
fn an_appearance_is_chosen(p: &mut Play) -> PlayResult {
    p.expect("Appearance: Light").to_exist()?;
    p.click("Dark")?;
    p.expect("Appearance: Dark").to_exist()
}
