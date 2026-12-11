//! Gitree: git history viewer for many projects, with a focus on worktrees.

mod app;
mod graph_view;
mod worker;

use eframe::egui;
use gitree_core::{git, tree};

fn main() -> eframe::Result {
    // `gitree --dump <path>`: prints the loaded model, with no GUI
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
        // `gitree path1 path2…` adds these repositories at startup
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
        Err(e) => eprintln!("error: {e}"),
        Ok(s) => {
            println!(
                "{} ({}) — git dir {}",
                s.name,
                s.path.display(),
                s.git_dir.display()
            );
            for (i, w) in s.worktrees.iter().enumerate() {
                println!(
                    "  wt{i} {:<12} {:<20} dirty={} {}",
                    w.name,
                    w.branch.as_deref().unwrap_or("-"),
                    w.dirty,
                    w.path.display()
                );
            }
            let links: Vec<_> = s.branches.iter().map(|b| b.link).collect();
            for line in tree::lines(&links, |a, b| s.branches[*a].name.cmp(&s.branches[*b].name)) {
                let b = &s.branches[line.node];
                let parent = b.link.parent.map_or("", |p| s.branches[p].name.as_str());
                let wt = b.worktree.map(|w| format!(" wt{w}")).unwrap_or_default();
                println!(
                    "  {}{} {}{wt}",
                    line.prefix,
                    b.name,
                    b.link.relation.label(parent)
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
