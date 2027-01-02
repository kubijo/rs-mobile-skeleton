use gallery::prelude::*;

use crate::globals::Globals;

scene_meta! { title: "Parts" }

const SCREENS: [&str; 3] = ["TIMER", "HISTORY", "ABOUT"];

#[scene]
fn toggle(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let label = ctx.text("label", "Tell me when it ends").get();
    let on = ctx.toggle("on", false);
    let enabled = ctx.toggle("enabled", true).get();
    let args = args! {
        appearance: globals.appearance(), label: label, on: on.get(), enabled: enabled
    };
    let shown = ctx.compose_stage(ui, Stage::Fit, "toggle", args);
    if let Some(changed) = shown.event("onChange") {
        on.set(changed);
    }
}

#[scene]
fn tab_bar(ctx: &mut SceneCtx, ui: &mut Ui, globals: &Globals) {
    let selected = ctx.select("selected", &SCREENS, 0);
    let args = args! { appearance: globals.appearance(), selected: SCREENS[selected.get()] };
    let shown = ctx.compose_stage(ui, (412.0, 64.0), "tab-bar", args);
    if let Some(screen) = shown.event::<String>("onSelect") {
        selected.select(&screen);
    }
}

#[play(toggle)]
fn a_click_switches_it(p: &mut Play) -> PlayResult {
    let switch = || By::new().role(Role::Switch);
    p.expect(switch()).not().to_be_checked()?;
    p.click(switch())?;
    p.expect(switch()).to_be_checked()
}

#[play(tab_bar)]
fn a_click_selects_a_tab(p: &mut Play) -> PlayResult {
    let tab = |name| By::new().role(Role::Tab).label(name);
    p.expect(tab("Timer")).to_be_selected()?;
    p.click(tab("About"))?;
    p.expect(tab("About")).to_be_selected()
}
