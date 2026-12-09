//! Toqa/Tcl-Tk GUI model: widget tree construction from Tk commands,
//! option parsing, geometry managers (pack/grid/place), and bind rules.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

/// Widget classes known to the toolkit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetClass {
    Toplevel,
    Frame,
    Label,
    Button,
    Entry,
    Text,
    Canvas,
    Listbox,
    Checkbutton,
    Radiobutton,
    Scale,
    Menu,
    Menubutton,
    Scrollbar,
    Labelframe,
    Panedwindow,
    Unknown,
}

impl WidgetClass {
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "toplevel" | "." => Self::Toplevel,
            "frame" => Self::Frame,
            "label" => Self::Label,
            "button" => Self::Button,
            "entry" => Self::Entry,
            "text" => Self::Text,
            "canvas" => Self::Canvas,
            "listbox" => Self::Listbox,
            "checkbutton" => Self::Checkbutton,
            "radiobutton" => Self::Radiobutton,
            "scale" => Self::Scale,
            "menu" => Self::Menu,
            "menubutton" => Self::Menubutton,
            "scrollbar" => Self::Scrollbar,
            "labelframe" => Self::Labelframe,
            "panedwindow" => Self::Panedwindow,
            _ => Self::Unknown,
        }
    }
}

/// Geometry manager applied to a widget.
#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    Pack {
        side: Option<String>,
        fill: Option<String>,
        expand: bool,
        padx: Option<i64>,
        pady: Option<i64>,
    },
    Grid {
        row: i64,
        column: i64,
        rowspan: i64,
        columnspan: i64,
        sticky: Option<String>,
    },
    Place {
        x: i64,
        y: i64,
    },
}

/// A widget node in the tree.
#[derive(Debug, Clone)]
pub struct Widget {
    /// Tk path name, e.g. ".frame1.button2".
    pub path: String,
    pub class: WidgetClass,
    /// Parent path ("." for toplevels).
    pub parent: String,
    /// Raw options map (-text → "Hi").
    pub options: BTreeMap<String, String>,
    pub geometry: Option<Geometry>,
    /// bind rules: event pattern → script.
    pub binds: Vec<(String, String)>,
    /// child widget indices.
    pub children: Vec<String>,
}

impl Widget {
    pub fn text(&self) -> Option<&str> {
        self.options.get("-text").map(String::as_str)
    }
}

/// The whole UI tree.
#[derive(Debug, Default)]
pub struct Ui {
    pub widgets: BTreeMap<String, Widget>,
    /// Toplevel paths in creation order.
    pub toplevels: Vec<String>,
}

impl Ui {
    pub fn get(&self, path: &str) -> Option<&Widget> {
        self.widgets.get(path)
    }
    /// Find a widget by class anywhere.
    pub fn find_by_class(&self, class: WidgetClass) -> Vec<&Widget> {
        self.widgets.values().filter(|w| w.class == class).collect()
    }
}

// ---------- command parsing ----------

/// A parsed Tk command: `cmd arg arg -opt val -opt val ...`
#[derive(Debug, Clone)]
pub struct Command {
    pub name: String,
    pub args: Vec<String>,
}

/// Tokenize a Tcl-ish command line: braces group, quotes group,
/// backslash escapes.
pub fn tokenize(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut depth = 0i32;
    while let Some(c) = chars.next() {
        match c {
            '{' if depth >= 0 => {
                depth += 1;
                cur.push(c);
            }
            '}' if depth > 0 => {
                depth -= 1;
                cur.push(c);
            }
            '"' if depth == 0 => {
                // quoted string — consume to closing quote
                cur.push(c);
                for c2 in chars.by_ref() {
                    cur.push(c2);
                    if c2 == '"' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Strip one level of Tcl quoting from a token.
pub fn unquote(tok: &str) -> String {
    let t = tok.trim();
    if t.len() >= 2 {
        let b = t.as_bytes();
        if (b[0] == b'"' && b[t.len() - 1] == b'"') || (b[0] == b'{' && b[t.len() - 1] == b'}') {
            return t[1..t.len() - 1].to_string();
        }
    }
    t.to_string()
}

/// Split a command's trailing args into positional + option pairs.
/// Tk convention: options start with `-` and pair with a value.
pub fn split_options(args: &[String]) -> (Vec<String>, BTreeMap<String, String>) {
    let mut pos = Vec::new();
    let mut opts = BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let a = unquote(&args[i]);
        if a.starts_with('-') && i + 1 < args.len() {
            opts.insert(a, unquote(&args[i + 1]));
            i += 2;
        } else if a.starts_with('-') && is_flag(&a) {
            opts.insert(a, "1".into());
            i += 1;
        } else {
            pos.push(a);
            i += 1;
        }
    }
    (pos, opts)
}

fn is_flag(opt: &str) -> bool {
    matches!(opt, "-takefocus" | "-highlightthickness")
}

/// Parse a script into widget tree + geometry + binds.
/// Handles: `class path ?opts?`, `pack/grid/place ?opts?`,
/// `bind path ?pattern? script`, `toplevel path`.
pub fn build_ui(script: &str) -> Ui {
    let mut ui = Ui::default();
    for raw in script.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let toks = tokenize(line);
        if toks.is_empty() {
            continue;
        }
        let cmd = &toks[0];
        match cmd.as_str() {
            "toplevel" => {
                if let Some(path) = toks.get(1).map(|t| unquote(t)) {
                    ui.widgets.insert(
                        path.clone(),
                        Widget {
                            path: path.clone(),
                            class: WidgetClass::Toplevel,
                            parent: ".".into(),
                            options: BTreeMap::new(),
                            geometry: None,
                            binds: Vec::new(),
                            children: Vec::new(),
                        },
                    );
                    ui.toplevels.push(path);
                }
            }
            "pack" | "grid" | "place" => {
                if let Some(path) = toks.get(1).map(|t| unquote(t)) {
                    let (_, opts) = split_options(&toks[2..]);
                    if let Some(w) = ui.widgets.get_mut(&path) {
                        w.geometry = Some(match cmd.as_str() {
                            "pack" => Geometry::Pack {
                                side: opts.get("-side").cloned(),
                                fill: opts.get("-fill").cloned(),
                                expand: opts
                                    .get("-expand")
                                    .map(|v| v == "1" || v == "true")
                                    .unwrap_or(false),
                                padx: opts.get("-padx").and_then(|v| v.parse().ok()),
                                pady: opts.get("-pady").and_then(|v| v.parse().ok()),
                            },
                            "grid" => Geometry::Grid {
                                row: opts.get("-row").and_then(|v| v.parse().ok()).unwrap_or(0),
                                column: opts
                                    .get("-column")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                                rowspan: opts
                                    .get("-rowspan")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(1),
                                columnspan: opts
                                    .get("-columnspan")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(1),
                                sticky: opts.get("-sticky").cloned(),
                            },
                            _ => Geometry::Place {
                                x: opts.get("-x").and_then(|v| v.parse().ok()).unwrap_or(0),
                                y: opts.get("-y").and_then(|v| v.parse().ok()).unwrap_or(0),
                            },
                        });
                    }
                }
            }
            "bind" => {
                // bind path ?pattern? script
                if let Some(path) = toks.get(1).map(|t| unquote(t)) {
                    let (pos, _) = split_options(&toks[2..]);
                    let (pattern, script_body) = if pos.len() >= 2 {
                        (pos[0].clone(), pos[1..].join(" "))
                    } else if pos.len() == 1 {
                        ("<Button-1>".into(), pos[0].clone())
                    } else {
                        continue;
                    };
                    if let Some(w) = ui.widgets.get_mut(&path) {
                        w.binds.push((pattern, script_body));
                    }
                }
            }
            _ => {
                // widget constructor: first token is class
                let class = WidgetClass::parse(cmd);
                if class == WidgetClass::Unknown && cmd != "." {
                    continue;
                }
                if let Some(path) = toks.get(1).map(|t| unquote(t)) {
                    let (_, opts) = split_options(&toks[2..]);
                    let parent = parent_of(&path);
                    if let Some(pw) = ui.widgets.get_mut(&parent) {
                        pw.children.push(path.clone());
                    }
                    ui.widgets.insert(
                        path.clone(),
                        Widget {
                            path: path.clone(),
                            class,
                            parent,
                            options: opts,
                            geometry: None,
                            binds: Vec::new(),
                            children: Vec::new(),
                        },
                    );
                }
            }
        }
    }
    ui
}

/// Parent path of a widget path: ".a.b.c" → ".a.b"; ".a" → "."
fn parent_of(path: &str) -> String {
    match path.rfind('.') {
        Some(0) | None => ".".into(),
        Some(i) => path[..i].to_string(),
    }
}

/// Collect all widgets of a class in creation order.
pub fn by_class(ui: &Ui, class: WidgetClass) -> Vec<&Widget> {
    ui.widgets.values().filter(|w| w.class == class).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_braces_and_quotes() {
        let t = tokenize("button .b -text {Hello World} -command {puts hi}");
        assert_eq!(t[0], "button");
        assert_eq!(t[3], "{Hello World}");
        assert_eq!(t[5], "{puts hi}");
    }

    #[test]
    fn builds_widget_tree() {
        let ui = build_ui(
            "frame .f -bg white\n\
             label .f.l1 -text \"Hi\"\n\
             button .f.b1 -text Go -command {exit}\n\
             pack .f.l1 -side left -fill both -expand 1\n\
             grid .f.b1 -row 0 -column 1 -sticky nsew\n",
        );
        assert_eq!(ui.widgets.len(), 3);
        let l1 = ui.get(".f.l1").unwrap();
        assert_eq!(l1.class, WidgetClass::Label);
        assert_eq!(l1.text(), Some("Hi"));
        assert_eq!(l1.parent, ".f");
        assert_eq!(
            l1.geometry,
            Some(Geometry::Pack {
                side: Some("left".into()),
                fill: Some("both".into()),
                expand: true,
                padx: None,
                pady: None,
            })
        );
        let b1 = ui.get(".f.b1").unwrap();
        assert!(matches!(
            b1.geometry,
            Some(Geometry::Grid {
                row: 0,
                column: 1,
                ..
            })
        ));
    }

    #[test]
    fn handles_binds_and_toplevels() {
        let ui = build_ui(
            "toplevel .win\n\
             canvas .win.c\n\
             bind .win.c <Button-1> {draw_dot %x %y}\n",
        );
        assert_eq!(ui.toplevels, vec![".win".to_string()]);
        let c = ui.get(".win.c").unwrap();
        assert_eq!(c.binds.len(), 1);
        assert_eq!(c.binds[0].0, "<Button-1>");
    }

    #[test]
    fn place_geometry() {
        let ui = build_ui("frame .f\nlabel .f.l\nplace .f.l -x 10 -y 20\n");
        assert_eq!(
            ui.get(".f.l").unwrap().geometry,
            Some(Geometry::Place { x: 10, y: 20 })
        );
    }
}
