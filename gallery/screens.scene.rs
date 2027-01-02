use gallery::prelude::*;

use crate::globals::Globals;

scene_meta! { title: "Screens" }

/// The sizes of some real screens, one for each layout.
const DEVICES: [(&str, (f32, f32)); 3] = [
    ("Phone", (412.0, 915.0)),
    ("Tablet", (800.0, 1280.0)),
    ("Television", (960.0, 540.0)),
];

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

#[play(about)]
fn an_appearance_is_chosen(p: &mut Play) -> PlayResult {
    p.expect("Appearance: Light").to_exist()?;
    p.click("Dark")?;
    p.expect("Appearance: Dark").to_exist()
}
