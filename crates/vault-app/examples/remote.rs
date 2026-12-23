//! Remote control: runs the real window without a screen, clicks, types and takes
//! screenshots. See `scripts/README.md`.

use anyhow::{Context, anyhow, bail};
use eframe::egui::{self, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vault_app::{Action, VaultApp};

const HELP: &str = "usage: remote DATA_FOLDER STEP...
steps: add-folder PATH | click LABEL | hover LABEL | type TEXT | wait | list | screenshot FILE.png";

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let data = PathBuf::from(args.next().context(HELP)?);
    let mut window = Harness::builder()
        .with_size(Vec2::new(1180.0, 760.0))
        // The window has the fonts of the system; this one does not.
        .allow_missing_glyphs()
        .wgpu()
        .build_ui_state(
            |ui: &mut egui::Ui, app: &mut Option<VaultApp>| {
                let app = app.get_or_insert_with(|| {
                    VaultApp::new(ui.ctx(), data.join("index.db"), Arc::new(|| None))
                });
                app.show(ui);
            },
            None,
        );
    window.run_steps(3);
    while let Some(step) = args.next() {
        let mut value = || args.next().with_context(|| format!("{step} needs a value"));
        match step.as_str() {
            "add-folder" => app(&mut window)?.execute(Action::AddFolder(value()?.into())),
            "click" => find(&window, &value()?)?.click(),
            "hover" => find(&window, &value()?)?.hover(),
            "type" => {
                let text = value()?;
                find(&window, "Search")?.focus();
                window.run_steps(2);
                find(&window, "Search")?.type_text(&text);
            }
            "wait" => app(&mut window)?.wait_until_idle(),
            "list" => println!("{:#?}", window.root()),
            "screenshot" => {
                // Enough frames for tooltips and animations to finish.
                window.run_steps(60);
                screenshot(&mut window, Path::new(&value()?))?;
            }
            _ => bail!("unknown step {step:?}\n{HELP}"),
        }
        window.run_steps(5);
    }
    Ok(())
}

fn app<'a>(window: &'a mut Harness<'_, Option<VaultApp>>) -> anyhow::Result<&'a mut VaultApp> {
    window
        .state_mut()
        .as_mut()
        .context("the window is not open")
}

/// The first element with this text; a list can show it several times.
fn find<'a>(
    window: &'a Harness<'_, Option<VaultApp>>,
    label: &'a str,
) -> anyhow::Result<egui_kittest::Node<'a>> {
    window
        .query_all(by().label(label))
        .next()
        .with_context(|| format!("nothing on screen is called {label:?}"))
}

fn screenshot(window: &mut Harness<'_, Option<VaultApp>>, file: &Path) -> anyhow::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let image = window.render().map_err(|error| anyhow!(error))?;
    image.save(file)?;
    println!("{}", file.display());
    Ok(())
}
