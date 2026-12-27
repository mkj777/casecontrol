//! What screen readers see and what they can do: the boxes that have a name or a text, handed to Windows' UI
//! Automation through AccessKit. It costs nothing until a program asks for it.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, AriaCurrent, Live, Node, NodeId,
    Rect, Role as Kind, TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_windows::{Adapter, QueuedEvents};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};

use crate::field;
use crate::style::flag;
use crate::ui::{Access, Ask, Content, Id, Role, Ui};

const ROOT: NodeId = NodeId(0);

/// Tells a screen reader what changed. [`Events::raise`] can bring messages back to the window.
#[must_use]
pub(crate) struct Events(QueuedEvents);

impl Events {
    pub(crate) fn raise(self) {
        self.0.raise();
    }
}

impl std::fmt::Debug for Events {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Events")
    }
}

/// What was asked for, from any thread, until the window looks at it.
type Asked = Arc<Mutex<Vec<ActionRequest>>>;

struct Handler<F> {
    asked: Asked,
    wake: F,
}

impl<F: Fn() + Send> ActionHandler for Handler<F> {
    fn do_action(&mut self, request: ActionRequest) {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        (self.wake)();
    }
}

/// The tree follows right after the first question, see [`Reader::object`].
struct Later;

impl ActivationHandler for Later {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        None
    }
}

/// The connection to screen readers of a window that is on screen.
pub(crate) struct Reader {
    adapter: Adapter,
    asked: Asked,
    title: &'static str,
    active: bool,
}

impl Reader {
    /// `wake` is called from any thread when [`Reader::take`] has something.
    pub(crate) fn new(
        hwnd: HWND,
        title: &'static str,
        focused: bool,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let asked = Asked::default();
        let handler = Handler {
            asked: asked.clone(),
            wake,
        };
        Self {
            adapter: Adapter::new(hwnd, focused, handler),
            asked,
            title,
            active: false,
        }
    }

    /// Answers `WM_GETOBJECT`. The answer has to be turned into a result while nothing is borrowed.
    pub(crate) fn object(
        &mut self,
        w: WPARAM,
        l: LPARAM,
        ui: &Ui,
    ) -> (Option<impl Into<LRESULT> + use<>>, Option<Events>) {
        let answer = self.adapter.handle_wm_getobject(w, l, &mut Later);
        let first = answer.is_some() && !self.active;
        self.active |= first;
        let events = if first { self.update(ui) } else { None };
        (answer, events)
    }

    /// Tells what is on screen now, if anybody listens.
    pub(crate) fn update(&mut self, ui: &Ui) -> Option<Events> {
        let title = self.title;
        self.adapter.update_if_active(|| describe(ui, title)).map(Events)
    }

    /// Tells that the window got or lost the keyboard focus.
    pub(crate) fn focus(&mut self, on: bool) -> Option<Events> {
        self.adapter.update_window_focus_state(on).map(Events)
    }

    /// What was asked for since the last call.
    pub(crate) fn take(&self) -> Vec<Ask> {
        let list = std::mem::take(&mut *self.asked.lock().unwrap_or_else(PoisonError::into_inner));
        list.into_iter()
            .filter_map(|r| {
                let id = Id(r.target_node.0);
                Some(match (r.action, r.data) {
                    (Action::Click | Action::Expand | Action::Collapse, _) => Ask::Click(id),
                    (Action::Focus, _) => Ask::Focus(id),
                    (Action::ScrollIntoView, _) => Ask::Show(id),
                    (Action::ShowContextMenu, _) => Ask::Menu(id),
                    (Action::SetValue, Some(ActionData::NumericValue(v))) => Ask::Number(id, v),
                    (Action::SetValue, Some(ActionData::Value(v))) => Ask::Text(id, v.into()),
                    _ => return None,
                })
            })
            .collect()
    }
}

/// The whole interface as a tree for screen readers.
fn describe(ui: &Ui, title: &str) -> TreeUpdate {
    let mut out = Tree {
        ui,
        nodes: Vec::new(),
        used: HashSet::from([ROOT]),
    };
    let mut kids = Vec::new();
    for root in ui.told_roots() {
        out.add(root, (Id::NONE, ""), &mut kids);
    }
    let mut root = Node::new(Kind::Window);
    root.set_label(title);
    root.set_children(kids);
    let focus = ui
        .focus
        .map(|f| NodeId(f.0))
        .filter(|f| out.used.contains(f))
        .unwrap_or(ROOT);
    out.nodes.push((ROOT, root));
    TreeUpdate {
        nodes: out.nodes,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

struct Tree<'a> {
    ui: &'a Ui,
    nodes: Vec<(NodeId, Node)>,
    used: HashSet<NodeId>,
}

impl Tree<'_> {
    /// Adds the box `i` and what is in it. Boxes that only arrange others are left out; `kids` belongs to the box
    /// around it that is not.
    fn add(&mut self, i: usize, parent: (Id, &str), kids: &mut Vec<NodeId>) {
        let ui = self.ui;
        let n = &ui.tree[i];
        if n.style.has(flag::INERT) {
            return;
        }
        let (mut node, name) = match (&n.access, &n.content) {
            (Some(a), _) => (told(a), a.name.as_str()),
            // a text that only repeats the name of its control is not read twice
            (None, Content::Text { text, .. }) if !text.is_empty() && **text != *parent.1 => {
                let mut node = Node::new(Kind::Label);
                node.set_value(&**text);
                (node, "")
            }
            _ => {
                for k in Ui::kids(&ui.tree, i) {
                    self.add(k, parent, kids);
                }
                return;
            }
        };
        let mut id = if n.id == Id::NONE {
            parent.0.with(("part", kids.len()))
        } else {
            n.id
        };
        while !self.used.insert(NodeId(id.0)) {
            id = id.with("again");
        }
        kids.push(NodeId(id.0));
        let k = f64::from(ui.scale());
        let r = n.rect;
        node.set_bounds(Rect {
            x0: f64::from(r.x) * k,
            y0: f64::from(r.y) * k,
            x1: f64::from(r.right()) * k,
            y1: f64::from(r.bottom()) * k,
        });
        for (flags, action) in [
            (flag::CLICK, Action::Click),
            (flag::FOCUS, Action::Focus),
            (flag::FOCUS, Action::ScrollIntoView),
            (flag::MENU, Action::ShowContextMenu),
        ] {
            if n.style.has(flags) {
                node.add_action(action);
            }
        }
        // a control has no parts, but a row that is one can have others in it: they are told after it
        let mut beside = false;
        match n.access.as_ref().map(|a| a.role) {
            Some(Role::Slider) if n.style.has(flag::DRAG) => node.add_action(Action::SetValue),
            Some(Role::TextField | Role::PasswordField) => {
                if n.style.has(flag::EDIT) {
                    node.add_action(Action::SetValue);
                }
                self.text_run(i, id, &mut node);
            }
            Some(
                Role::Button
                | Role::CheckBox
                | Role::Heading
                | Role::MenuItem
                | Role::MenuItemRadio
                | Role::RadioButton
                | Role::Select
                | Role::Slider
                | Role::Switch,
            )
            | None => beside = true,
            _ => {
                let mut inner = Vec::new();
                for k in Ui::kids(&ui.tree, i) {
                    self.add(k, (id, name), &mut inner);
                }
                node.set_children(inner);
            }
        }
        self.nodes.push((NodeId(id.0), node));
        if beside {
            for k in Ui::kids(&ui.tree, i) {
                self.controls(k, parent, kids);
            }
        }
    }

    /// Adds the controls in the box `i`, but none of its texts.
    fn controls(&mut self, i: usize, parent: (Id, &str), kids: &mut Vec<NodeId>) {
        let n = &self.ui.tree[i];
        if n.access.is_some() && n.style.has(flag::FOCUS) {
            return self.add(i, parent, kids);
        }
        if !n.style.has(flag::INERT) {
            for k in Ui::kids(&self.ui.tree, i) {
                self.controls(k, parent, kids);
            }
        }
    }

    /// The text in a field letter by letter, with the caret, so that it can be read with the arrow keys.
    fn text_run(&mut self, i: usize, id: Id, field: &mut Node) {
        let ui = self.ui;
        let Some((at, text, laid)) = ui.text_below(i) else {
            return;
        };
        let value = field.value().unwrap_or_default().to_owned();
        let k = ui.scale();
        let run_id = NodeId(id.with("text").0);
        let mut run = Node::new(Kind::TextRun);
        run.set_character_lengths(value.chars().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
        run.set_word_starts(
            field::word_starts(&value)
                .into_iter()
                .map(|w| w as u8)
                .collect::<Vec<_>>(),
        );
        if *text == *value {
            // where each character starts, in UTF-16 units and on screen
            let mut unit = 0;
            let mut edges = vec![0.0];
            for c in value.chars() {
                unit += c.len_utf16();
                edges.push(laid.caret(unit).0 * k);
            }
            run.set_character_widths(edges.windows(2).map(|e| e[1] - e[0]).collect::<Vec<_>>());
            edges.pop();
            run.set_character_positions(edges);
            let r = ui.tree[at].rect;
            run.set_bounds(Rect {
                x0: f64::from(r.x * k),
                y0: f64::from(r.y * k),
                x1: f64::from(r.right() * k),
                y1: f64::from(r.bottom() * k),
            });
        }
        if let Some(e) = ui.edit.as_ref().filter(|e| e.id == ui.tree[i].id) {
            let place = |unit: usize| TextPosition {
                node: run_id,
                character_index: String::from_utf16_lossy(
                    &e.text.encode_utf16().take(unit).collect::<Vec<_>>(),
                )
                .chars()
                .count(),
            };
            field.set_text_selection(TextSelection {
                anchor: place(e.from),
                focus: place(e.to),
            });
        }
        run.set_value(value);
        self.used.insert(run_id);
        self.nodes.push((run_id, run));
        field.set_children(vec![run_id]);
    }
}

fn told(a: &Access) -> Node {
    let mut node = Node::new(match a.role {
        Role::Alert => Kind::Alert,
        Role::AlertDialog => Kind::AlertDialog,
        Role::Button => Kind::Button,
        Role::CheckBox => Kind::CheckBox,
        Role::Dialog => Kind::Dialog,
        Role::Group => Kind::Group,
        Role::Heading => Kind::Heading,
        Role::List => Kind::List,
        Role::ListItem => Kind::ListItem,
        Role::Menu => Kind::Menu,
        Role::MenuItem => Kind::MenuItem,
        Role::MenuItemRadio => Kind::MenuItemRadio,
        Role::RadioButton => Kind::RadioButton,
        Role::RadioGroup => Kind::RadioGroup,
        Role::Select => Kind::ComboBox,
        Role::Slider => Kind::Slider,
        Role::Status => Kind::Status,
        Role::Switch => Kind::Switch,
        Role::TextField => Kind::TextInput,
        Role::PasswordField => Kind::PasswordInput,
    });
    if !a.name.is_empty() {
        node.set_label(a.name.as_str());
    }
    if let Some(v) = &a.value {
        match a.role {
            Role::Select | Role::Slider | Role::TextField | Role::PasswordField => node.set_value(v.as_str()),
            _ => node.set_description(v.as_str()),
        }
    }
    if let Some([value, min, max, step]) = a.range {
        node.set_numeric_value(value);
        node.set_min_numeric_value(min);
        node.set_max_numeric_value(max);
        node.set_numeric_value_step(step);
    }
    if let Some(on) = a.checked {
        node.set_toggled(on.into());
    }
    if let Some(open) = a.expanded {
        node.set_expanded(open);
    }
    if a.current {
        node.set_aria_current(AriaCurrent::Page);
    }
    if a.disabled {
        node.set_disabled();
    }
    if a.level > 0 {
        node.set_level(a.level.into());
    }
    match a.role {
        Role::Alert => node.set_live(Live::Assertive),
        Role::Status => node.set_live(Live::Polite),
        Role::Dialog | Role::AlertDialog => node.set_modal(),
        _ => {}
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons;
    use crate::stage::Stage;
    use crate::style::Style;
    use crate::theme;
    use crate::widgets::{self as w, Button, IconButton};

    fn tree(ui: &Ui) -> Vec<(Kind, String)> {
        let update = describe(ui, "Test");
        // every child exists exactly once, or AccessKit would panic
        let ids: HashSet<NodeId> = update.nodes.iter().map(|n| n.0).collect();
        assert_eq!(ids.len(), update.nodes.len());
        let named: usize = update.nodes.iter().map(|n| n.1.children().len()).sum();
        assert_eq!(named + 1, update.nodes.len());
        update
            .nodes
            .iter()
            .map(|(_, n)| (n.role(), n.label().or(n.value()).unwrap_or_default().to_owned()))
            .collect()
    }

    #[test]
    fn controls_are_told_with_their_role_and_texts_only_once() {
        let mut name = String::from("Movie night 🎬");
        let mut stage = Stage::new(
            move |ui: &mut Ui| {
                w::caption(ui, "Startup");
                Button::new("Rescan").show(ui);
                IconButton::new("Close", &icons::X).show(ui);
                w::switch(ui, "Start with Windows", "Opens in the tray.", true, false);
                ui.boxed(Style::row(), |ui| ui.text("Free text", theme::MD, theme::TEXT));
                let id = ui.id("name");
                let look = field::FieldLook {
                    name: "Name",
                    placeholder: "",
                    w: 200.0,
                    font: theme::MD,
                    small: false,
                    max: 64,
                    invalid: false,
                    secret: false,
                    disabled: false,
                };
                ui.text_field(id, &mut name, look);
            },
            400.0,
            300.0,
            1.0,
        );
        stage.click("Name");
        let told = tree(&stage.ui);
        for (kind, name) in [
            (Kind::Heading, "Startup"),
            (Kind::Button, "Rescan"),
            (Kind::Button, "Close"),
            (Kind::Switch, "Start with Windows"),
            (Kind::Label, "Free text"),
            (Kind::TextInput, "Name"),
            (Kind::TextRun, "Movie night 🎬"),
        ] {
            assert!(told.contains(&(kind, name.into())), "{kind:?} {name}: {told:#?}");
        }
        assert!(!told.contains(&(Kind::Label, "Rescan".into())));
    }

    #[test]
    fn the_controls_of_a_row_that_is_one_itself_are_told_after_it() {
        let mut stage = Stage::new(
            |ui: &mut Ui| {
                let id = ui.id("row");
                let access = Access::new(Role::RadioButton, "Keyboard").checked(true);
                ui.told(id, Style::row().click().focus(), access, |ui| {
                    ui.text("Keyboard", theme::MD, theme::TEXT);
                    ui.boxed(Style::row(), |ui| {
                        w::toggle(ui, "Keyboard on", true, false);
                    });
                });
            },
            400.0,
            300.0,
            1.0,
        );
        stage.refresh();
        let expected = [(Kind::RadioButton, "Keyboard"), (Kind::Switch, "Keyboard on")];
        assert_eq!(tree(&stage.ui)[..2], expected.map(|(k, n)| (k, n.to_owned())));
    }

    #[test]
    fn a_dialog_hides_the_page_behind_it() {
        let mut stage = Stage::new(
            |ui: &mut Ui| {
                Button::new("Behind").show(ui);
                w::confirm(ui, "Delete profile", &["Really?"], "Delete", true, false);
            },
            600.0,
            400.0,
            1.0,
        );
        stage.refresh();
        let told = tree(&stage.ui);
        assert!(told.contains(&(Kind::AlertDialog, "Delete profile".into())));
        assert!(told.contains(&(Kind::Button, "Delete".into())));
        assert!(!told.contains(&(Kind::Button, "Behind".into())));
    }
}
