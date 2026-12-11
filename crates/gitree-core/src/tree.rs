//! The tree of the branches: each branch goes below the branch that it moves away from the least.
//! Git does not record where a branch starts, so the tree comes from the history.

/// How a node stands against its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// The top of the tree: no parent.
    Root,
    /// The same commit as the parent.
    Same,
    /// All the commits are in the parent.
    Merged,
    /// `ahead` commits that the parent does not have, and `behind` commits of the parent that the
    /// node does not have.
    Diverged { ahead: usize, behind: usize },
    /// No common history with the other branches, or no commit (a missing worktree).
    Unknown,
}

impl Relation {
    /// Gives the relation from the (ahead, behind) counts against the parent.
    pub fn from_counts(ahead: usize, behind: usize) -> Self {
        match (ahead, behind) {
            (0, 0) => Self::Same,
            (0, _) => Self::Merged,
            _ => Self::Diverged { ahead, behind },
        }
    }

    /// The short text that the tree shows after the name, such as "+2/-1" or "= main".
    pub fn label(&self, parent: &str) -> String {
        match *self {
            Self::Root | Self::Unknown => String::new(),
            Self::Same => format!("= {parent}"),
            Self::Merged => "merged".to_owned(),
            Self::Diverged { ahead, behind: 0 } => format!("+{ahead}"),
            Self::Diverged { ahead, behind } => format!("+{ahead}/-{behind}"),
        }
    }

    /// The long text of the label, for a tooltip.
    pub fn hint(&self, parent: &str) -> String {
        match *self {
            Self::Root => "The default branch".to_owned(),
            Self::Unknown => "No common history with the other branches".to_owned(),
            Self::Same => format!("The same commit as {parent}"),
            Self::Merged => format!("All the commits are in {parent}"),
            Self::Diverged { ahead, behind } => {
                format!(
                    "{ahead} commit(s) that {parent} does not have, {behind} commit(s) of {parent} missing"
                )
            }
        }
    }
}

/// The parent and the relation of a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub parent: Option<usize>,
    pub relation: Relation,
}

/// Builds the tree of `count` nodes.
///
/// - `root` is the top of the tree (the default branch).
/// - `can_parent[i]` is false for a node that cannot have children (a detached worktree).
/// - `counts(b, p)` gives the (ahead, behind) counts of node `b` against node `p`, or `None` when
///   they have no common history.
///
/// The parent of a node is the node against which it has the fewest commits of its own. On a tie,
/// the root wins, then the fewest commits behind, then the first node. A node that another node
/// contains goes below it only if that node is the root (a merged branch): otherwise the other
/// node was made from this one, and it is a child.
pub fn build(
    count: usize,
    root: usize,
    can_parent: &[bool],
    counts: impl Fn(usize, usize) -> Option<(usize, usize)>,
) -> Vec<Link> {
    let mut links: Vec<Link> = (0..count)
        .map(|b| match b == root {
            true => Link {
                parent: None,
                relation: Relation::Root,
            },
            false => best_parent(b, count, root, can_parent, &counts),
        })
        .collect();
    break_cycles(&mut links, root, &counts);
    links
}

fn best_parent(
    b: usize,
    count: usize,
    root: usize,
    can_parent: &[bool],
    counts: &impl Fn(usize, usize) -> Option<(usize, usize)>,
) -> Link {
    let best = (0..count)
        .filter(|&p| p != b && can_parent[p])
        .filter_map(|p| counts(b, p).map(|(ahead, behind)| (ahead, p != root, behind, p)))
        .filter(|&(ahead, not_root, behind, _)| !(not_root && ahead == 0 && behind > 0))
        .min();
    match best {
        Some((ahead, _, behind, p)) => Link {
            parent: Some(p),
            relation: Relation::from_counts(ahead, behind),
        },
        None => Link {
            parent: Some(root),
            relation: Relation::Unknown,
        },
    }
}

/// Two branches on the same commit can choose each other: such a node goes below the root.
fn break_cycles(
    links: &mut [Link],
    root: usize,
    counts: &impl Fn(usize, usize) -> Option<(usize, usize)>,
) {
    for start in 0..links.len() {
        let mut seen = vec![false; links.len()];
        let mut node = start;
        while let Some(p) = links[node].parent {
            if seen[p] {
                links[node] = Link {
                    parent: Some(root),
                    relation: counts(node, root)
                        .map_or(Relation::Unknown, |(a, b)| Relation::from_counts(a, b)),
                };
                break;
            }
            seen[node] = true;
            node = p;
        }
    }
}

/// One line of the tree, in the order of the display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub node: usize,
    /// The drawing on the left of the name, such as "│  └─ ".
    pub prefix: String,
}

/// Gives the lines of the tree, depth first. `order` sorts the children of a node.
pub fn lines(
    links: &[Link],
    mut order: impl FnMut(&usize, &usize) -> std::cmp::Ordering,
) -> Vec<Line> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); links.len()];
    let mut roots = Vec::new();
    for (i, l) in links.iter().enumerate() {
        match l.parent {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    for c in &mut children {
        c.sort_by(&mut order);
    }
    roots.sort_by(&mut order);

    let mut out = Vec::new();
    for r in roots {
        push_lines(r, "", None, &children, &mut out);
    }
    out
}

/// Adds the line of `node` and the lines of its children. `last` is `None` for a root.
fn push_lines(
    node: usize,
    indent: &str,
    last: Option<bool>,
    children: &[Vec<usize>],
    out: &mut Vec<Line>,
) {
    let (branch, next_indent) = match last {
        None => ("", String::new()),
        Some(true) => ("└─ ", format!("{indent}   ")),
        Some(false) => ("├─ ", format!("{indent}│  ")),
    };
    out.push(Line {
        node,
        prefix: format!("{indent}{branch}"),
    });
    let kids = &children[node];
    for (k, &c) in kids.iter().enumerate() {
        push_lines(c, &next_indent, Some(k + 1 == kids.len()), children, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A history as a table of (ahead, behind) counts: `t[b][p]`.
    fn table(t: &[&[Option<(usize, usize)>]]) -> impl Fn(usize, usize) -> Option<(usize, usize)> {
        let t: Vec<Vec<Option<(usize, usize)>>> = t.iter().map(|r| r.to_vec()).collect();
        move |b, p| t[b][p]
    }

    #[test]
    fn a_branch_goes_below_the_branch_it_moves_away_from_the_least() {
        // 0 = main, 1 = feature (2 commits on main), 2 = fix (1 commit on feature)
        let counts = table(&[
            &[None, Some((0, 2)), Some((0, 3))],
            &[Some((2, 0)), None, Some((0, 1))],
            &[Some((3, 0)), Some((1, 0)), None],
        ]);
        let links = build(3, 0, &[true; 3], counts);
        assert_eq!(links[0].relation, Relation::Root);
        assert_eq!(links[1].parent, Some(0));
        assert_eq!(
            links[1].relation,
            Relation::Diverged {
                ahead: 2,
                behind: 0
            }
        );
        assert_eq!(links[2].parent, Some(1));
        assert_eq!(
            links[2].relation,
            Relation::Diverged {
                ahead: 1,
                behind: 0
            }
        );
    }

    #[test]
    fn a_tie_goes_to_the_root_and_a_merged_branch_stays_below_it() {
        // 0 = main, 1 = same commit as main, 2 = merged into main
        let counts = table(&[
            &[None, Some((0, 0)), Some((4, 0))],
            &[Some((0, 0)), None, Some((4, 0))],
            &[Some((0, 4)), Some((0, 4)), None],
        ]);
        let links = build(3, 0, &[true; 3], counts);
        assert_eq!(links[1].parent, Some(0));
        assert_eq!(links[1].relation, Relation::Same);
        assert_eq!(links[2].parent, Some(0));
        assert_eq!(links[2].relation, Relation::Merged);
    }

    #[test]
    fn two_branches_on_one_commit_do_not_make_a_cycle() {
        // 0 = main, 1 and 2 on one commit, 3 commits after main
        let counts = table(&[
            &[None, Some((0, 3)), Some((0, 3))],
            &[Some((3, 0)), None, Some((0, 0))],
            &[Some((3, 0)), Some((0, 0)), None],
        ]);
        let links = build(3, 0, &[true; 3], counts);
        let out = lines(&links, |a, b| a.cmp(b));
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].node, 0);
    }

    #[test]
    fn a_node_that_cannot_be_a_parent_has_no_children() {
        // 0 = main, 1 = detached worktree, 2 = branch on the same commit as 1
        let counts = table(&[
            &[None, Some((0, 1)), Some((0, 1))],
            &[Some((1, 0)), None, Some((0, 0))],
            &[Some((1, 0)), Some((0, 0)), None],
        ]);
        let links = build(3, 0, &[true, false, true], counts);
        assert_eq!(links[2].parent, Some(0));
        assert_eq!(links[1].parent, Some(2));
    }

    #[test]
    fn a_node_without_common_history_goes_below_the_root() {
        let counts = table(&[&[None, None], &[None, None]]);
        let links = build(2, 0, &[true; 2], counts);
        assert_eq!(links[1].parent, Some(0));
        assert_eq!(links[1].relation, Relation::Unknown);
    }

    #[test]
    fn label_shows_the_relation_to_the_parent() {
        assert_eq!(Relation::Root.label("main"), "");
        assert_eq!(Relation::Same.label("main"), "= main");
        assert_eq!(Relation::Merged.label("main"), "merged");
        let ahead = Relation::Diverged {
            ahead: 2,
            behind: 0,
        };
        assert_eq!(ahead.label("main"), "+2");
        let both = Relation::Diverged {
            ahead: 2,
            behind: 3,
        };
        assert_eq!(both.label("main"), "+2/-3");
    }

    #[test]
    fn lines_draw_the_tree() {
        // main ─ a ─ c, main ─ b
        let link = |parent| Link {
            parent,
            relation: Relation::Same,
        };
        let links = [link(None), link(Some(0)), link(Some(0)), link(Some(1))];
        let out = lines(&links, |a, b| a.cmp(b));
        let drawn: Vec<(usize, &str)> = out.iter().map(|l| (l.node, l.prefix.as_str())).collect();
        assert_eq!(drawn, [(0, ""), (1, "├─ "), (3, "│  └─ "), (2, "└─ ")]);
    }
}
