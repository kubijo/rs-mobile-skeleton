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
fn timer(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let size = device(ctx);
    let hurry = ctx.toggle("hurry", false).get();
    let args = args! { appearance: globals.appearance(), hurry: hurry };
    let _ = ctx.compose_stage(ui, size, "timer-screen", args);
}

#[scene]
fn history(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let size = device(ctx);
    let empty = ctx.toggle("empty", false).get();
    let args = args! { appearance: globals.appearance(), empty: empty };
    let _ = ctx.compose_stage(ui, size, "history-screen", args);
}

#[scene]
fn about(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let size = device(ctx);
    let args = args! { appearance: globals.appearance() };
    let _ = ctx.compose_stage(ui, size, "about-screen", args);
}

#[play(timer)]
fn a_session_ends_by_itself(p: &mut Play) -> PlayResult {
    p.set_knob("hurry", true);
    p.click("1 min")?;
    p.click("Start 1 min")?;
    p.expect("Focusing").to_exist()?;
    p.idle(5 * 60)?;
    p.expect("Focusing").to_exist()?;
    p.expect("Today: 1").within(3 * 60).to_exist()
}

#[play(timer)]
fn a_stopped_session_does_not_count(p: &mut Play) -> PlayResult {
    p.click("Start 25 min")?;
    p.click("Stop")?;
    p.expect("Ready to focus").to_exist()?;
    p.expect("Today: 0").to_exist()
}

#[play(about)]
fn an_appearance_is_chosen(p: &mut Play) -> PlayResult {
    p.expect("Appearance: Light").to_exist()?;
    p.click("Dark")?;
    p.expect("Appearance: Dark").to_exist()
}
