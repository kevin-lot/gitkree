//! Gitree — visualiseur d'historique git multi-projets centré sur les worktrees.

mod app;
mod git;
mod graph;
mod graph_view;
mod worker;

use eframe::egui;

fn main() -> eframe::Result {
    // `gitree --dump <chemin>` : affiche le modèle chargé, sans interface
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--dump") {
        let path = std::path::PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."));
        dump(&path);
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gitree")
            .with_app_id("dev.kevin.gitree")
            .with_inner_size([1400.0, 850.0])
            .with_min_inner_size([900.0, 500.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Gitree",
        options,
        // `gitree chemin1 chemin2…` ajoute ces dépôts au démarrage
        Box::new(move |cc| {
            Ok(Box::new(app::GitreeApp::new(
                cc,
                args[1..].iter().map(Into::into),
            )))
        }),
    )
}

fn dump(path: &std::path::Path) {
    match git::load(path, 50) {
        Err(e) => eprintln!("erreur : {e}"),
        Ok(s) => {
            println!(
                "{} ({}) — git dir {}",
                s.name,
                s.path.display(),
                s.git_dir.display()
            );
            for (i, w) in s.worktrees.iter().enumerate() {
                println!(
                    "  wt{i} {:<12} {:<20} dirty={} +/-={:?} {}",
                    w.name,
                    w.branch.as_deref().unwrap_or("-"),
                    w.dirty,
                    w.ahead_behind,
                    w.path.display()
                );
            }
            for (c, g) in s.commits.iter().zip(&s.graph.rows) {
                let mut lanes = vec![' '; s.graph.max_lanes];
                for &l in &g.passing {
                    lanes[l] = '|';
                }
                lanes[g.lane] = if c.parents.len() > 1 { 'M' } else { '*' };
                let lanes: String = lanes.into_iter().collect();
                let refs: Vec<&str> = c.refs.iter().map(|r| r.name.as_str()).collect();
                println!(
                    "  {lanes}  {} mask={:03b} {:?} {}",
                    c.short, c.wt_mask, refs, c.summary
                );
            }
        }
    }
}
