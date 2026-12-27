//! The interface as data.
//!
//! The app describes its whole window as boxes in rows and columns ([`View::view`]). That happens once for every input
//! that changes something, and once more when the app reacted to it, so what is on screen always follows from the app's
//! state. Between two inputs nothing runs. A description costs far less than a millisecond; painting is limited to what
//! looks different ([`crate::scene`]).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::geom::{Color, Rect};
use crate::icon::{self, Icon, Mask};
use crate::scene::Image;
use crate::style::{Align, Cursor, Style, flag};
use crate::text::{Font, Fonts, Paragraph, Wrap};
use crate::theme;

/// Names a box from one description to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Id(pub(crate) u64);

impl Id {
    /// A box without a name.
    pub const NONE: Self = Self(0);

    /// The name `key` inside `self`.
    pub fn with(self, key: impl Hash) -> Self {
        let mut h = DefaultHasher::new();
        (self.0, key).hash(&mut h);
        // zero is "no name"
        Self(h.finish() | 1)
    }
}

/// Describes the window.
pub trait View {
    /// Adds the boxes of the window to `ui`.
    fn view(&mut self, ui: &mut Ui);
}

impl<F: FnMut(&mut Ui)> View for F {
    fn view(&mut self, ui: &mut Ui) {
        self(ui);
    }
}

/// Keys that are not text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    /// The menu key, or Shift+F10.
    Menu,
    /// Alt+Left, or the back button of the mouse.
    Back,
    /// Alt+Right, or the forward button of the mouse.
    Forward,
    /// A letter pressed with Ctrl.
    Letter(char),
    /// A digit from 1 to 9 pressed alone, while no text is typed.
    Digit(u8),
}

/// Keys held down during another input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    /// Shift.
    pub shift: bool,
    /// Ctrl.
    pub ctrl: bool,
}

/// Mouse buttons the interface knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Button {
    Left,
    Right,
}

/// An input. Positions are logical pixels in the window.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The pointer is at a point.
    Move(f32, f32, Mods),
    /// The pointer left the window.
    Leave,
    /// A button went down; the number counts clicks at the same place.
    Down(Button, f32, f32, Mods, u32),
    /// A button went up.
    Up(Button, f32, f32, Mods),
    /// The wheel moved by this many notches, up is positive.
    Wheel(f32, f32, f32),
    /// A key went down.
    Key(Key, Mods),
    /// A character was typed.
    Char(char),
    /// Text from the clipboard.
    Paste(String),
    /// The window got or lost the keyboard focus.
    Active(bool),
    /// The mouse capture was taken away.
    Cancel,
    /// The app's state changed, or a moment asked for with [`Ui::wake_in`] has come.
    Refresh,
}

/// What the app asks of its window.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// The same as Alt+F4.
    Close,
    /// Put a text on the clipboard.
    Copy(String),
    /// Show the menu of a text field (cut, copy, paste) at a point; the flag says whether something is selected.
    EditMenu(f32, f32, bool),
}

/// What a screen reader wants done to a box.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ask {
    Click(Id),
    Focus(Id),
    Show(Id),
    Menu(Id),
    Number(Id, f64),
    Text(Id, String),
}

/// How far a drag is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Phase {
    Start,
    Move,
    End,
}

/// The pointer on a box with [`Style::drag`], relative to the box.
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    /// How far it is.
    pub phase: Phase,
    /// Where the pointer is.
    pub x: f32,
    /// Where the pointer is.
    pub y: f32,
    /// Where it went down.
    pub from: (f32, f32),
    /// Keys held.
    pub mods: Mods,
    /// Clicks at this place, 2 for a double click.
    pub clicks: u32,
}

/// Where a box over the page stands.
#[derive(Debug, Clone, Copy)]
pub enum Place {
    /// Over the whole window.
    Window,
    /// Below another box, or above it where there is no room; at its left or right edge.
    Below(Id, Align, f32),
    /// At a point, moved so that it fits.
    Point(f32, f32),
}

/// A shape inside [`Ui::draw`], relative to the box.
#[derive(Debug, Clone)]
pub enum Draw {
    /// A rounded rectangle: area, radius, fill, line width, line colour, dashed.
    Shape(Rect, f32, Color, f32, Color, bool),
    /// The disc of all hues and saturations.
    Disc(Rect),
    /// Colours side by side: area, radius, the colours, whether they run into each other.
    Band(Rect, f32, Rc<[Color]>, bool),
    /// The slider that fills the box, its thumb at `at` (0 to 1).
    Slider {
        /// Where the thumb is.
        at: f32,
        /// Colour of the track.
        track: Color,
        /// Colour of the part before the thumb.
        range: Color,
        /// Colour of the thumb.
        thumb: Color,
    },
}

/// What a screen reader says a box is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Role {
    Alert,
    AlertDialog,
    Button,
    CheckBox,
    Dialog,
    Group,
    Heading,
    List,
    ListItem,
    Menu,
    MenuItem,
    MenuItemRadio,
    RadioButton,
    RadioGroup,
    Select,
    Slider,
    Status,
    Switch,
    TextField,
    /// A text field whose text is not told.
    PasswordField,
}

/// What a screen reader is told about a box.
#[derive(Debug, Clone)]
pub struct Access {
    pub(crate) role: Role,
    pub(crate) name: String,
    pub(crate) value: Option<String>,
    pub(crate) range: Option<[f64; 4]>,
    pub(crate) checked: Option<bool>,
    pub(crate) expanded: Option<bool>,
    pub(crate) current: bool,
    pub(crate) disabled: bool,
    pub(crate) level: u8,
}

impl Access {
    /// A box with this role and name.
    pub fn new(role: Role, name: impl Into<String>) -> Self {
        Self {
            role,
            name: name.into(),
            value: None,
            range: None,
            checked: None,
            expanded: None,
            current: false,
            disabled: false,
            level: 0,
        }
    }

    /// The value in words.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// The value as a number, its range and its step.
    pub fn range(mut self, value: f64, min: f64, max: f64, step: f64) -> Self {
        self.range = Some([value, min, max, step]);
        self
    }

    /// On or off, chosen or not.
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }

    /// Open or closed.
    pub fn expanded(mut self, open: bool) -> Self {
        self.expanded = Some(open);
        self
    }

    /// The current one of several, for example the page.
    pub fn current(mut self, on: bool) -> Self {
        self.current = on;
        self
    }

    /// Cannot be used now.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// The level of a heading.
    pub fn level(mut self, level: u8) -> Self {
        self.level = level;
        self
    }
}

pub(crate) enum Content {
    None,
    Text {
        text: Box<str>,
        font: Font,
        wrap: Wrap,
        color: Color,
        laid: Option<Rc<Paragraph>>,
    },
    Icon(Rc<Mask>, Color),
    Image(Rc<Image>),
    Draw(Vec<Draw>),
}

/// "No box" as an index.
pub(crate) const NIL: usize = usize::MAX;

pub(crate) struct Node {
    pub(crate) id: Id,
    pub(crate) style: Style,
    pub(crate) content: Content,
    pub(crate) parent: usize,
    pub(crate) first: usize,
    pub(crate) last: usize,
    pub(crate) next: usize,
    /// Narrowest and widest useful width.
    pub(crate) natural: Option<(f32, f32)>,
    pub(crate) rect: Rect,
    /// What the boxes around it let through.
    pub(crate) clip: Rect,
    /// Height of the children, for scrolling.
    pub(crate) inner_h: f32,
    pub(crate) access: Option<Box<Access>>,
}

#[derive(Debug, Clone, Copy)]
struct Press {
    id: Id,
    button: Button,
    from: (f32, f32),
    clicks: u32,
}

/// The one menu or panel that is open.
#[derive(Debug, Clone, Copy)]
struct Popup {
    id: Id,
    at: Option<(f32, f32)>,
    /// Gets the focus back.
    back: Option<Id>,
    /// Was just opened: the focus has to go in.
    fresh: bool,
    menu: bool,
    /// Was described in this pass.
    seen: bool,
}

/// The input that has not been used yet.
#[derive(Default)]
struct Pending {
    click: Option<Id>,
    menu: Option<(Id, f32, f32)>,
    key: Option<(Key, Mods)>,
    text: Option<String>,
    drag: Option<(Id, Phase, Mods)>,
    /// A value set by a screen reader.
    value: Option<(Id, f64)>,
    /// The drag ends with this pass.
    released: bool,
    moved: bool,
    wheel: f32,
    left: Option<Id>,
    /// What was typed in the text field that lost the focus.
    left_text: Option<(Id, String)>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Scroll {
    pub(crate) y: f32,
    pub(crate) max: f32,
    pub(crate) view: f32,
}

/// The text field being edited.
#[derive(Debug, Clone)]
pub(crate) struct Edit {
    pub(crate) id: Id,
    pub(crate) text: String,
    /// Both ends of the selection in UTF-16 units; the caret is the second.
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) shift: f32,
    pub(crate) undo: Vec<(String, usize)>,
    pub(crate) redo: Vec<(String, usize)>,
    pub(crate) since: Instant,
    /// Where the caret stands in the window, for the input method.
    pub(crate) caret: Rect,
}

/// The state of the interface: the description on screen, where the pointer and the focus are, what is open.
pub struct Ui {
    /// Fonts and glyphs.
    pub fonts: Fonts,
    /// The page draws the line around the window itself, because Windows does not.
    pub framed: bool,
    /// The boxes on screen.
    pub(crate) tree: Vec<Node>,
    /// Boxes over the page, in the order they are painted. The first is the page.
    pub(crate) roots: Vec<(usize, Place)>,
    // being built
    nodes: Vec<Node>,
    new_roots: Vec<(usize, Place)>,
    open: usize,
    scope: Id,
    /// Width and height of the window. The height is what the page asks for.
    pub(crate) size: (f32, f32),
    /// Greatest height of the window.
    pub(crate) most: f32,
    /// The height the page asked for last. While a button is held down the window keeps the one it has.
    pub(crate) asked: f32,
    icons: Vec<(*const Icon, u32, u32, Rc<Mask>)>,
    // pointer
    pointer: Option<(f32, f32)>,
    mods: Mods,
    hover: Vec<Id>,
    press: Option<Press>,
    /// The scrollbar being dragged and where on its thumb.
    bar: Option<(Id, f32)>,
    // keyboard
    pub(crate) focus: Option<Id>,
    pub(crate) ring: bool,
    /// The space bar chose something: the spaces that come until the next key are no text.
    spent: bool,
    pub(crate) active: bool,
    pub(crate) edit: Option<Edit>,
    /// A selection in a selectable text: its box, both ends.
    pub(crate) marked: Option<(Id, usize, usize)>,
    pending: Pending,
    popup: Option<Popup>,
    modal: Option<Id>,
    modal_seen: Option<Id>,
    modal_back: Option<Id>,
    pub(crate) scrolls: Vec<(Id, Scroll)>,
    pub(crate) tip: Option<(Id, String, Align)>,
    tip_since: Option<(Id, Instant)>,
    tip_off: Option<Id>,
    again: bool,
    wake: Option<Instant>,
    now: Instant,
    pub(crate) commands: Vec<Command>,
}

impl std::fmt::Debug for Ui {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ui")
            .field("size", &self.size)
            .field("boxes", &self.tree.len())
            .field("hover", &self.hover)
            .field("focus", &self.focus)
            .finish_non_exhaustive()
    }
}

/// How long the pointer rests on a control before its name shows.
const NAME_DELAY: Duration = Duration::from_millis(500);
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 100.0;
/// Room between a scrollbar and the edges of its box.
const BAR_GAP: f32 = 3.0;

impl Ui {
    /// An empty interface for a window `w` logical pixels wide and at most `most` high.
    pub fn new(fonts: Fonts, w: f32, most: f32) -> Self {
        Self {
            fonts,
            framed: false,
            tree: Vec::new(),
            roots: Vec::new(),
            nodes: Vec::new(),
            new_roots: Vec::new(),
            open: NIL,
            scope: Id::NONE,
            size: (w, 0.0),
            most,
            asked: 0.0,
            icons: Vec::new(),
            pointer: None,
            mods: Mods::default(),
            hover: Vec::new(),
            press: None,
            bar: None,
            focus: None,
            ring: false,
            spent: false,
            active: true,
            edit: None,
            marked: None,
            pending: Pending::default(),
            popup: None,
            modal: None,
            modal_seen: None,
            modal_back: None,
            scrolls: Vec::new(),
            tip: None,
            tip_since: None,
            tip_off: None,
            again: false,
            wake: None,
            now: Instant::now(),
            commands: Vec::new(),
        }
    }

    // ---- describing -------------------------------------------------------------------------------------------------

    /// The name `key` inside the box being described.
    pub fn id(&self, key: impl Hash) -> Id {
        self.scope.with(key)
    }

    /// Width and height of the window in logical pixels.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// Width and height of the window in device pixels.
    pub fn pixels(&self) -> (i32, i32) {
        let px = |v: f32| (v * self.scale()).round() as i32;
        (px(self.size.0), px(self.size.1))
    }

    /// How high the window can get, in logical pixels.
    pub fn most(&self) -> f32 {
        self.most
    }

    /// Device pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.fonts.scale()
    }

    /// `v` logical pixels as whole device pixels, at least one, in logical pixels.
    pub fn hair(&self, v: f32) -> f32 {
        (v * self.scale()).floor().max(1.0) / self.scale()
    }

    fn push(&mut self, id: Id, style: Style, content: Content, parent: usize) -> usize {
        let i = self.nodes.len();
        self.nodes.push(Node {
            id,
            style,
            content,
            parent,
            first: NIL,
            last: NIL,
            next: NIL,
            natural: None,
            rect: Rect::default(),
            clip: Rect::default(),
            inner_h: 0.0,
            access: None,
        });
        if parent != NIL {
            let last = std::mem::replace(&mut self.nodes[parent].last, i);
            if last == NIL {
                self.nodes[parent].first = i;
            } else {
                self.nodes[last].next = i;
            }
        }
        i
    }

    fn within<R>(&mut self, i: usize, id: Id, f: impl FnOnce(&mut Self) -> R) -> R {
        let open = std::mem::replace(&mut self.open, i);
        let scope = self.scope;
        if id != Id::NONE {
            self.scope = id;
        }
        let r = f(self);
        self.open = open;
        self.scope = scope;
        r
    }

    /// Adds a box and, inside it, what `f` adds.
    pub fn boxed<R>(&mut self, style: Style, f: impl FnOnce(&mut Self) -> R) -> R {
        self.named(Id::NONE, style, f)
    }

    /// Adds a box with a name.
    pub fn named<R>(&mut self, id: Id, style: Style, f: impl FnOnce(&mut Self) -> R) -> R {
        let i = self.push(id, style, Content::None, self.open);
        self.within(i, id, f)
    }

    /// Adds a box with a name that a screen reader is told about.
    pub fn told<R>(&mut self, id: Id, style: Style, access: Access, f: impl FnOnce(&mut Self) -> R) -> R {
        let i = self.push(id, style, Content::None, self.open);
        self.nodes[i].access = Some(Box::new(access));
        self.within(i, id, f)
    }

    /// Adds a box over the page.
    pub fn over<R>(
        &mut self,
        id: Id,
        place: Place,
        style: Style,
        access: Option<Access>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let i = self.push(id, style, Content::None, NIL);
        self.nodes[i].access = access.map(Box::new);
        self.new_roots.push((i, place));
        self.within(i, id, f)
    }

    /// Adds empty room.
    pub fn space(&mut self, w: f32, h: f32) {
        self.push(
            Id::NONE,
            Style::row().size(w, h).rigid(),
            Content::None,
            self.open,
        );
    }

    /// Adds room that takes what is left.
    pub fn spring(&mut self) {
        self.push(Id::NONE, Style::row().fill(), Content::None, self.open);
    }

    /// Adds a text in a box of its own style.
    pub fn text_in(&mut self, id: Id, style: Style, text: &str, font: Font, wrap: Wrap, color: Color) {
        let content = Content::Text {
            text: text.into(),
            font,
            wrap,
            color,
            laid: None,
        };
        self.push(id, style, content, self.open);
    }

    /// Adds one line of text.
    pub fn text(&mut self, text: &str, font: Font, color: Color) {
        self.text_in(Id::NONE, Style::row(), text, font, Wrap::No, color);
    }

    /// Adds one line of text that ends in an ellipsis where it does not fit. Then all of it shows when the pointer
    /// rests on it.
    pub fn text_cut(&mut self, text: &str, font: Font, color: Color) {
        let id = self.id(("cut", text));
        let style = Style::row().min_w(0.0).hit();
        self.text_in(id, style, text, font, Wrap::Ellipsis, color);
        let cut = |n: &Node| matches!(&n.content, Content::Text { laid: Some(p), .. } if p.cut);
        if self.node(id).is_some_and(cut) {
            self.name_tip(id, text);
        }
    }

    /// Adds text that wraps.
    pub fn text_wrap(&mut self, text: &str, font: Font, color: Color) {
        self.text_in(Id::NONE, Style::row(), text, font, Wrap::Words, color);
    }

    /// Adds text that wraps and can be selected and copied.
    pub fn text_select(&mut self, key: impl Hash, text: &str, font: Font, color: Color) {
        let id = self.id(key);
        let mut style = Style::row().drag().cursor(Cursor::Text).min_w(0.0);
        if self.nodes[self.open].style.col {
            // only as wide as the text, so that a press beside it does not select
            style = style.own(Align::Start);
        }
        let style = Style {
            flags: style.flags | flag::SELECT,
            ..style
        };
        self.mark(id);
        self.text_in(id, style, text, font, Wrap::Words, color);
    }

    /// Width of one line of `text`.
    pub fn measure(&mut self, text: &str, font: Font) -> f32 {
        self.fonts.paragraph(text, font, Wrap::No, 0.0).w
    }

    /// Adds an icon of `size` logical pixels.
    pub fn icon(&mut self, icon: &'static Icon, size: f32, color: Color) {
        self.icon_thick(icon, size, size * 2.0 / 24.0, color);
    }

    /// Adds an icon with lines `stroke` logical pixels wide; with 0 its shapes are filled.
    pub fn icon_thick(&mut self, icon: &'static Icon, size: f32, stroke: f32, color: Color) {
        let (px, line) = (size * self.scale(), stroke * self.scale());
        let key = (std::ptr::from_ref(icon), px.to_bits(), line.to_bits());
        let known = self.icons.iter().find(|(a, b, c, _)| (*a, *b, *c) == key);
        let mask = match known {
            Some((.., m)) => m.clone(),
            None => {
                let m = Rc::new(icon::draw(icon, px, line));
                self.icons.push((key.0, key.1, key.2, m.clone()));
                m
            }
        };
        self.push(
            Id::NONE,
            Style::row().size(size, size).rigid(),
            Content::Icon(mask, color),
            self.open,
        );
    }

    /// Adds a picture that fills a box of `w` x `h`.
    pub fn image(&mut self, image: Rc<Image>, w: f32, h: f32) {
        self.push(
            Id::NONE,
            Style::row().size(w, h).rigid(),
            Content::Image(image),
            self.open,
        );
    }

    /// Adds a box with shapes the caller placed.
    pub fn draw(&mut self, id: Id, style: Style, access: Option<Access>, shapes: Vec<Draw>) {
        let i = self.push(id, style, Content::Draw(shapes), self.open);
        self.nodes[i].access = access.map(Box::new);
    }

    // ---- asking -----------------------------------------------------------------------------------------------------

    /// Describes the window once more after this pass, because the state changed.
    pub fn refresh(&mut self) {
        self.again = true;
    }

    /// Describes the window again at `at`, at the latest.
    pub fn wake_at(&mut self, at: Instant) {
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    /// When the window has to be described again without an input, if ever.
    pub fn next_wake(&self) -> Option<Instant> {
        self.wake
    }

    /// The time this pass takes as now.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// Asks something of the window.
    pub fn command(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Takes the commands of the last passes.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }

    /// Whether the box was clicked, or chosen with the keyboard. True once.
    pub fn clicked(&mut self, id: Id) -> bool {
        let hit = self.pending.click == Some(id);
        if hit {
            self.pending.click = None;
            self.again = true;
        }
        hit
    }

    /// Where the context menu of the box was asked for. Some once.
    pub fn menu_asked(&mut self, id: Id) -> Option<(f32, f32)> {
        let (_, x, y) = self.pending.menu.filter(|(m, ..)| *m == id)?;
        self.pending.menu = None;
        self.again = true;
        Some((x, y))
    }

    /// Whether the pointer is over the box.
    pub fn hovered(&self, id: Id) -> bool {
        self.hover.contains(&id) && self.press.is_none_or(|p| p.id == id || p.id == Id::NONE)
    }

    /// Whether the box is held down.
    pub fn pressed(&self, id: Id) -> bool {
        self.hover.contains(&id) && self.press.is_some_and(|p| p.id == id && p.button == Button::Left)
    }

    /// Whether the box has the keyboard focus.
    pub fn focused(&self, id: Id) -> bool {
        self.focus == Some(id)
    }

    /// Gives the keyboard focus to a box.
    pub fn set_focus(&mut self, id: Id) {
        self.move_focus(Some(id));
        self.again = true;
    }

    /// Whether the box lost the focus since the last pass. True once.
    pub fn left(&mut self, id: Id) -> bool {
        let hit = self.pending.left == Some(id);
        if hit {
            self.pending.left = None;
            self.again = true;
        }
        hit
    }

    /// Whether a text field has the focus.
    pub fn is_typing(&self) -> bool {
        self.edit.is_some()
    }

    /// What is typed in the text field so far.
    pub fn typing(&self, id: Id) -> Option<String> {
        self.edit.as_ref().filter(|e| e.id == id).map(|e| e.text.clone())
    }

    /// What was typed in the text field when it lost the focus. Some once.
    pub fn left_text(&mut self, id: Id) -> Option<String> {
        let (_, text) = self.pending.left_text.take_if(|l| l.0 == id)?;
        self.again = true;
        Some(text)
    }

    /// The keys held down with the last input.
    pub fn mods(&self) -> Mods {
        self.mods
    }

    /// Whether the pointer moved since the last pass.
    pub fn pointer_moved(&self) -> bool {
        self.pending.moved
    }

    /// The key that was pressed while the box had the focus, if `want` accepts it.
    pub fn key(&mut self, id: Id, want: impl FnOnce(Key, Mods) -> bool) -> Option<(Key, Mods)> {
        let (key, mods) = self.pending.key?;
        if self.focus != Some(id) || !want(key, mods) {
            return None;
        }
        self.pending.key = None;
        self.again = true;
        Some((key, mods))
    }

    /// The key that was pressed anywhere in the window, if `want` accepts it. An open dialog keeps every key.
    pub fn any_key(&mut self, want: impl FnOnce(Key, Mods) -> bool) -> bool {
        self.modal.is_none() && self.take_key(want)
    }

    fn take_key(&mut self, want: impl FnOnce(Key, Mods) -> bool) -> bool {
        let hit = self.pending.key.is_some_and(|(k, m)| want(k, m));
        if hit {
            self.pending.key = None;
            self.again = true;
        }
        hit
    }

    /// The text that was typed or pasted while the box had the focus.
    pub(crate) fn typed(&mut self, id: Id) -> Option<String> {
        if self.focus != Some(id) {
            return None;
        }
        let text = self.pending.text.take()?;
        self.again = true;
        Some(text)
    }

    /// Notches the wheel moved over the box: a text field only takes them while it has the focus.
    pub fn wheel(&mut self, id: Id) -> f32 {
        if !self.takes_wheel(id) || self.pending.wheel == 0.0 {
            return 0.0;
        }
        self.again = true;
        std::mem::take(&mut self.pending.wheel)
    }

    fn takes_wheel(&self, id: Id) -> bool {
        self.hover.contains(&id)
            && self.node(id).is_some_and(|n| {
                n.style.has(flag::WHEEL) || (n.style.has(flag::EDIT) && self.focus == Some(id))
            })
    }

    /// The pointer on a box with [`Style::drag`].
    pub fn drag(&mut self, id: Id) -> Option<Drag> {
        let (_, phase, mods) = self.pending.drag.filter(|(d, ..)| *d == id)?;
        let press = self.press.filter(|p| p.id == id)?;
        let r = self.rect(id)?;
        let (x, y) = self.pointer.unwrap_or(press.from);
        self.pending.drag = None;
        self.again = true;
        Some(Drag {
            phase,
            x: x - r.x,
            y: y - r.y,
            from: (press.from.0 - r.x, press.from.1 - r.y),
            mods,
            clicks: press.clicks,
        })
    }

    /// The value a screen reader set for the box. Some once.
    pub(crate) fn asked_value(&mut self, id: Id) -> Option<f64> {
        let (_, value) = self.pending.value.take_if(|v| v.0 == id)?;
        self.again = true;
        Some(value)
    }

    /// Whether the pointer is dragging the box.
    pub fn dragging(&self, id: Id) -> bool {
        self.press.is_some_and(|p| p.id == id && p.button == Button::Left)
    }

    /// Where the pointer is over the box, relative to it.
    pub fn pointer_in(&self, id: Id) -> Option<(f32, f32)> {
        if !self.hover.contains(&id) {
            return None;
        }
        let (r, (x, y)) = (self.rect(id)?, self.pointer?);
        Some((x - r.x, y - r.y))
    }

    /// Where the box is on screen.
    pub fn rect(&self, id: Id) -> Option<Rect> {
        self.tree.iter().find(|n| n.id == id).map(|n| n.rect)
    }

    // ---- menus, panels and dialogs ----------------------------------------------------------------------------------

    /// Whether the menu or panel `id` is open.
    pub fn is_open(&self, id: Id) -> bool {
        self.popup.is_some_and(|p| p.id == id)
    }

    /// Opens the menu or panel `id`, at a point or below its button.
    pub fn open(&mut self, id: Id, at: Option<(f32, f32)>, menu: bool) {
        let back = match self.popup {
            Some(p) => p.back,
            None => self.focus,
        };
        self.popup = Some(Popup {
            id,
            at,
            back,
            fresh: true,
            menu,
            seen: true,
        });
        self.tip = None;
        self.again = true;
    }

    /// Closes the open menu or panel; the focus goes back to where it was.
    pub fn close(&mut self) {
        if let Some(p) = self.popup.take() {
            self.move_focus(p.back);
            self.again = true;
        }
    }

    /// Adds the panel `id` if it is open.
    pub fn panel(&mut self, id: Id, place: Place, style: Style, access: Access, f: impl FnOnce(&mut Self)) {
        let Some(p) = self.popup.as_mut().filter(|p| p.id == id) else {
            return;
        };
        p.seen = true;
        let place = p.at.map_or(place, |(x, y)| Place::Point(x, y));
        self.over(id.with("panel"), place, style.hit(), Some(access), f);
    }

    /// Adds a dialog over the page. While it is there, nothing else can be used.
    pub fn dialog(&mut self, id: Id, style: Style, access: Access, f: impl FnOnce(&mut Self)) {
        self.modal_seen = Some(id);
        let backdrop = Style::row().center().pad(16.0).bg(theme::BACKDROP).hit();
        self.over(id.with("backdrop"), Place::Window, backdrop, None, |ui| {
            ui.told(id, style.hit(), access, f);
        });
    }

    /// Whether the backdrop of the dialog was clicked or Escape was pressed.
    pub fn dismissed(&mut self, id: Id) -> bool {
        self.clicked(id.with("backdrop")) || (self.popup.is_none() && self.take_key(|k, _| k == Key::Escape))
    }

    /// Shows `text` below the box while the pointer is over it or it has the focus.
    pub fn tooltip(&mut self, id: Id, text: &str, align: Align) {
        if self.tip_off != Some(id) && (self.hovered(id) || (self.ring && self.focus == Some(id))) {
            self.tip = Some((id, text.to_owned(), align));
        }
    }

    /// Shows the name of a control when the pointer rests on it.
    pub fn name_tip(&mut self, id: Id, text: &str) {
        if !self.hovered(id) || self.press.is_some() || self.tip_off == Some(id) || self.is_open(id) {
            return;
        }
        let since = match self.tip_since {
            Some((at, since)) if at == id => since,
            _ => {
                self.tip_since = Some((id, self.now));
                self.now
            }
        };
        if self.now >= since + NAME_DELAY {
            self.tip = Some((id, text.to_owned(), Align::Start));
        } else {
            self.wake_at(since + NAME_DELAY);
        }
    }

    // ---- for the window ---------------------------------------------------------------------------------------------

    /// Changes how many device pixels a logical pixel has. [`Ui::resize`] has to follow.
    pub fn set_scale(&mut self, scale: f32) {
        self.fonts.set_scale(scale);
        self.icons.clear();
    }

    /// The mouse pointer to show.
    pub fn cursor(&self) -> Cursor {
        if self.bar.is_some() {
            return Cursor::Arrow;
        }
        if let Some(n) = self.press.and_then(|p| self.node(p.id)) {
            return n.style.cursor;
        }
        let mut cursors = self.chain().into_iter().map(|i| self.tree[i].style.cursor);
        cursors.find(|c| *c != Cursor::Arrow).unwrap_or_default()
    }

    /// Whether a mouse button is held down on something.
    pub fn is_pressed(&self) -> bool {
        self.press.is_some() || self.bar.is_some()
    }

    /// Does what a screen reader asked for. [`Event::Refresh`] has to follow.
    pub(crate) fn ask(&mut self, ask: Ask) {
        let (id, flags) = match &ask {
            Ask::Click(id) => (*id, flag::CLICK),
            Ask::Focus(id) => (*id, flag::FOCUS),
            Ask::Show(id) => (*id, u32::MAX),
            Ask::Menu(id) => (*id, flag::MENU),
            Ask::Number(id, _) => (*id, flag::DRAG),
            Ask::Text(id, _) => (*id, flag::EDIT),
        };
        // like a press with the mouse, it closes a menu it is not meant for
        if self.popup.is_some() && !self.reachable(id, flags) {
            self.close();
        }
        if !self.reachable(id, flags) {
            return;
        }
        match ask {
            Ask::Click(id) => self.pending.click = Some(id),
            Ask::Focus(id) => {
                self.ring = true;
                self.move_focus(Some(id));
                self.show(id);
            }
            Ask::Show(id) => self.show(id),
            Ask::Menu(id) => {
                let r = self.rect(id).unwrap_or_default();
                self.pending.menu = Some((id, r.x + 8.0, r.y + 8.0));
            }
            Ask::Number(id, value) => self.pending.value = Some((id, value)),
            Ask::Text(id, text) => {
                self.move_focus(Some(id));
                if let Some(e) = &mut self.edit {
                    e.select_all();
                }
                self.pending.text = Some(text);
            }
        }
    }

    /// Whether the box is there, does one of these things, and is not behind something.
    fn reachable(&self, id: Id, flags: u32) -> bool {
        let mut hit = false;
        for r in self.active_roots() {
            self.walk(r, &mut |i| {
                hit |= self.tree[i].id == id && self.tree[i].style.has(flags)
            });
        }
        hit
    }

    /// The roots a screen reader is told about: with a dialog open only it and what belongs to it.
    pub(crate) fn told_roots(&self) -> Vec<usize> {
        let all = self.roots.iter().map(|r| r.0);
        let Some(m) = self.modal else {
            return all.collect();
        };
        let panel = self.popup.map(|p| p.id.with("panel"));
        all.filter(|&r| self.tree[r].id == m.with("backdrop") || Some(self.tree[r].id) == panel)
            .collect()
    }

    /// The first text in the box `i`: its index, what it says and how it is laid out.
    pub(crate) fn text_below(&self, i: usize) -> Option<(usize, &str, &Paragraph)> {
        if let Content::Text {
            text, laid: Some(p), ..
        } = &self.tree[i].content
        {
            return Some((i, text, p));
        }
        Self::kids(&self.tree, i).find_map(|k| self.text_below(k))
    }

    // ---- input ------------------------------------------------------------------------------------------------------

    /// Handles an input: describes the window again if it changes anything. Returns whether it did.
    pub fn event(&mut self, app: &mut dyn View, event: Event) -> bool {
        self.now = Instant::now();
        let changed = self.take(event);
        if changed {
            self.describe(app);
        }
        changed
    }

    /// The window is about to go: a drag ends where it is, and a field is left with what was typed in it.
    pub fn finish(&mut self, app: &mut dyn View) {
        let typing = self.edit.is_some();
        if typing {
            self.move_focus(None);
        }
        if self.let_go() || typing {
            self.now = Instant::now();
            self.describe(app);
        }
    }

    /// Changes the width of the window and how high it may get, and describes it.
    pub fn resize(&mut self, app: &mut dyn View, w: f32, most: f32) {
        if (self.size.0, self.most) != (w, most) {
            (self.size.0, self.most) = (w, most);
            if self.popup.is_some_and(|p| p.menu) {
                self.close();
            }
        }
        self.now = Instant::now();
        self.describe(app);
    }

    fn take(&mut self, event: Event) -> bool {
        if let Event::Move(.., mods)
        | Event::Down(_, _, _, mods, _)
        | Event::Up(.., mods)
        | Event::Key(_, mods) = event
        {
            self.mods = mods;
        }
        match event {
            Event::Move(x, y, mods) => {
                if self.pointer == Some((x, y)) {
                    return false;
                }
                self.pointer = Some((x, y));
                self.pending.moved = true;
                if self.bar.is_some() {
                    return self.drag_bar();
                }
                let hovering = self.find_hover();
                if let Some(p) = self.press
                    && self.node(p.id).is_some_and(|n| n.style.has(flag::DRAG))
                {
                    self.pending.drag = Some((p.id, Phase::Move, mods));
                    return true;
                }
                // in a menu the pointer takes the highlight back from the arrow keys, also without leaving an entry
                let menu = self
                    .popup
                    .is_some_and(|p| p.menu && self.hover.contains(&p.id.with("panel")));
                hovering || menu || self.hover_has(flag::TRACK)
            }
            Event::Leave => {
                self.pointer = None;
                self.press.is_none() && self.find_hover()
            }
            Event::Down(button, x, y, mods, clicks) => {
                self.pointer = Some((x, y));
                self.find_hover();
                self.down(button, mods, clicks);
                true
            }
            Event::Up(button, x, y, mods) => {
                self.pointer = Some((x, y));
                self.find_hover();
                self.up(button, mods);
                true
            }
            Event::Cancel => self.let_go(),
            Event::Wheel(x, y, notches) => {
                self.pointer = Some((x, y));
                self.find_hover();
                self.tip_off = None;
                if self.hover.iter().any(|id| self.takes_wheel(*id)) {
                    self.pending.wheel += notches;
                    return true;
                }
                self.scroll_hovered(-notches * NOTCH)
            }
            Event::Key(key, mods) => {
                self.key_down(key, mods);
                true
            }
            Event::Char(c) => {
                self.spent &= c == ' ';
                !self.spent && !c.is_control() && self.put(c.to_string())
            }
            Event::Paste(text) => self.put(text),
            Event::Active(on) => {
                self.active = on;
                self.let_go();
                if !on && self.popup.is_some_and(|p| p.menu) {
                    self.close();
                }
                true
            }
            Event::Refresh => true,
        }
    }

    /// Text for what has the focus; without one nobody gets it, not even later.
    fn put(&mut self, text: String) -> bool {
        let wanted = self.focus.is_some();
        self.pending.text = wanted.then_some(text);
        wanted
    }

    /// Something else took the pointer: a drag ends where it is, any other press never happened.
    fn let_go(&mut self) -> bool {
        let Some(p) = self.press else {
            return self.bar.take().is_some();
        };
        if p.button == Button::Left && self.node(p.id).is_some_and(|n| n.style.has(flag::DRAG)) {
            self.pending.drag = Some((p.id, Phase::End, self.mods));
            self.pending.released = true;
        } else {
            self.press = None;
        }
        true
    }

    fn down(&mut self, button: Button, mods: Mods, clicks: u32) {
        // a second button does not take a running drag away, which would then never end
        if button == Button::Right
            && self.press.is_some_and(|p| {
                p.button == Button::Left && self.node(p.id).is_some_and(|n| n.style.has(flag::DRAG))
            })
        {
            return;
        }
        self.ring = false;
        self.marked = None;
        // a press outside closes what is open; on its own button that is all it does
        if let Some(p) = self.popup
            && !self.hover.contains(&p.id.with("panel"))
        {
            let own = self.hover.contains(&p.id) && p.at.is_none();
            self.popup = None;
            if own && button == Button::Left {
                self.move_focus(Some(p.id));
                self.press = None;
                return;
            }
        }
        if button == Button::Left && self.grab_bar() {
            return;
        }
        let at = self.pointer.unwrap_or_default();
        let chain = self.chain();
        let find = |flags: u32| {
            chain
                .iter()
                .map(|&i| &self.tree[i])
                .find(|n| n.style.has(flags))
                .map(|n| n.id)
        };
        let (target, focus) = (find(flag::CLICK | flag::DRAG), find(flag::FOCUS));
        // a click next to everything in a dialog leaves the focus where it is
        if focus.is_some() || self.modal.is_none() {
            self.move_focus(focus);
        }
        self.tip_off = target;
        let backdrop = self.modal.map(|m| m.with("backdrop"));
        let id = target
            .or(backdrop.filter(|b| self.hover.first() == Some(b)))
            .unwrap_or(Id::NONE);
        self.press = Some(Press {
            id,
            button,
            from: at,
            clicks,
        });
        if button == Button::Left && self.node(id).is_some_and(|n| n.style.has(flag::DRAG)) {
            self.pending.drag = Some((id, Phase::Start, mods));
        }
    }

    fn up(&mut self, button: Button, mods: Mods) {
        if button == Button::Left && self.bar.take().is_some() {
            return;
        }
        let Some(p) = self.press.filter(|p| p.button == button) else {
            return;
        };
        match button {
            Button::Left => {
                if self.node(p.id).is_some_and(|n| n.style.has(flag::DRAG)) {
                    // the press is dropped after the pass, so that `drag` still finds it
                    self.pending.drag = Some((p.id, Phase::End, mods));
                    self.pending.released = true;
                    return;
                }
                let backdrop = self.modal.is_some_and(|m| m.with("backdrop") == p.id);
                let on_it = if backdrop {
                    self.hover.first() == Some(&p.id)
                } else {
                    self.hover.contains(&p.id)
                };
                if p.id != Id::NONE && on_it {
                    self.pending.click = Some(p.id);
                }
            }
            Button::Right => {
                let (x, y) = self.pointer.unwrap_or_default();
                let node = self
                    .chain()
                    .into_iter()
                    .find(|&i| self.tree[i].style.has(flag::MENU | flag::EDIT));
                if node.is_some_and(|i| self.tree[i].style.has(flag::EDIT)) {
                    self.edit_menu(x, y);
                } else {
                    self.pending.menu = node.map(|i| (self.tree[i].id, x, y));
                }
            }
        }
        self.press = None;
    }

    fn key_down(&mut self, key: Key, mods: Mods) {
        // who moves around with the keyboard has to see where the focus is
        self.ring |= matches!(
            key,
            Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End
        );
        self.tip_off = None;
        self.spent = false;
        if matches!(key, Key::Digit(_)) && self.is_typing() {
            return;
        }
        if key == Key::Escape && self.popup.is_some() {
            self.close();
            return;
        }
        let node = self.focus.and_then(|f| self.node(f));
        let (id, style, rect) = match node {
            Some(n) => (n.id, n.style, n.rect),
            None => (Id::NONE, Style::row(), Rect::default()),
        };
        if key == Key::Letter('c') && self.marked.is_some() {
            self.copy_marked();
            return;
        }
        if key == Key::Menu {
            if style.has(flag::EDIT) {
                let at = self.caret().unwrap_or(rect);
                self.edit_menu(at.x, at.bottom());
            } else {
                let mut i = self.tree.iter().position(|n| n.id == id).unwrap_or(NIL);
                while i != NIL && !self.tree[i].style.has(flag::MENU) {
                    i = self.tree[i].parent;
                }
                self.pending.menu = self.tree.get(i).map(|n| (n.id, n.rect.x + 8.0, n.rect.y + 8.0));
            }
            return;
        }
        if matches!(key, Key::Enter | Key::Space) && !style.has(flag::EDIT) {
            if style.has(flag::CLICK) {
                self.pending.click = Some(id);
                self.spent = key == Key::Space;
                return;
            }
            if id != Id::NONE && !style.has(flag::FOCUS) {
                // out of order for a moment: that is no wish to scroll
                return;
            }
        }
        self.pending.key = Some((key, mods));
    }

    fn edit_menu(&mut self, x: f32, y: f32) {
        let selected = self.edit.as_ref().is_some_and(|e| e.from != e.to);
        self.commands.push(Command::EditMenu(x, y, selected));
    }

    /// What a key does that no control wanted.
    fn default_key(&mut self, key: Key, mods: Mods) {
        let menu = self.popup.is_some_and(|p| p.menu);
        match key {
            Key::Tab if menu => self.close(),
            Key::Tab => self.step_focus(!mods.shift),
            Key::Up | Key::Down if menu => self.step_focus(key == Key::Down),
            Key::Home | Key::End if menu => {
                let all = self.focusable();
                let to = if key == Key::Home { all.first() } else { all.last() };
                self.move_focus(to.copied());
            }
            _ => {
                let Some((id, s)) = self.main_scroll() else {
                    return;
                };
                let by = match key {
                    Key::Up => -40.0,
                    Key::Down => 40.0,
                    Key::PageUp => -s.view * 0.875,
                    Key::PageDown => s.view * 0.875,
                    Key::Space => s.view * if mods.shift { -0.875 } else { 0.875 },
                    Key::Home => f32::MIN,
                    Key::End => f32::MAX,
                    _ => return,
                };
                self.scroll_by(id, by);
            }
        }
        self.again = true;
    }

    /// Moves the focus to the next or the previous control, and around at the ends.
    fn step_focus(&mut self, forward: bool) {
        let all = self.focusable();
        let Some(last) = all.len().checked_sub(1) else {
            return;
        };
        let at = self.focus.and_then(|f| all.iter().position(|a| *a == f));
        let to = match (at, forward) {
            (Some(i), true) if i < last => i + 1,
            (_, true) => 0,
            (Some(i), false) if i > 0 => i - 1,
            (_, false) => last,
        };
        self.move_focus(Some(all[to]));
        self.show(all[to]);
    }

    fn move_focus(&mut self, to: Option<Id>) {
        if self.focus != to {
            if let Some(old) = self.focus {
                self.pending.left = Some(old);
            }
            self.focus = to;
            if let Some(e) = self.edit.take() {
                self.pending.left_text = Some((e.id, e.text));
            }
        }
    }

    // ---- the tree on screen -----------------------------------------------------------------------------------------

    pub(crate) fn node(&self, id: Id) -> Option<&Node> {
        (id != Id::NONE)
            .then(|| self.tree.iter().find(|n| n.id == id))
            .flatten()
    }

    pub(crate) fn kids(tree: &[Node], i: usize) -> impl Iterator<Item = usize> + '_ {
        let mut k = tree[i].first;
        std::iter::from_fn(move || {
            (k != NIL).then(|| {
                let at = k;
                k = tree[at].next;
                at
            })
        })
    }

    fn hit(&self, i: usize, x: f32, y: f32) -> Option<usize> {
        let n = &self.tree[i];
        if n.style.has(flag::INERT)
            || !n.clip.contains(x, y)
            || (n.style.has(flag::CLIP) && !n.rect.contains(x, y))
        {
            return None;
        }
        let mut hit = (n.style.has(flag::HIT) && n.rect.contains(x, y)).then_some(i);
        for k in Self::kids(&self.tree, i) {
            hit = self.hit(k, x, y).or(hit);
        }
        hit
    }

    /// The box under the pointer and the ones around it, innermost first.
    fn chain(&self) -> Vec<usize> {
        let Some((x, y)) = self.pointer else {
            return Vec::new();
        };
        let mut at = self
            .roots
            .iter()
            .rev()
            .find_map(|&(root, _)| self.hit(root, x, y));
        let mut out = Vec::new();
        while let Some(i) = at {
            out.push(i);
            at = Some(self.tree[i].parent).filter(|p| *p != NIL);
        }
        out
    }

    fn find_hover(&mut self) -> bool {
        let chain: Vec<Id> = self
            .chain()
            .into_iter()
            .map(|i| self.tree[i].id)
            .filter(|id| *id != Id::NONE)
            .collect();
        if chain == self.hover {
            return false;
        }
        if self.tip_off.is_some_and(|t| !chain.contains(&t)) {
            self.tip_off = None;
        }
        if self.tip_since.is_some_and(|(t, _)| !chain.contains(&t)) {
            self.tip_since = None;
        }
        self.hover = chain;
        true
    }

    fn hover_has(&self, flags: u32) -> bool {
        self.chain()
            .first()
            .is_some_and(|&i| self.tree[i].style.has(flags))
    }

    /// The root the keyboard works in: an open panel, else a dialog, else the page with what floats over it.
    fn active_roots(&self) -> Vec<usize> {
        let of = |id: Id| {
            self.roots
                .iter()
                .map(|r| r.0)
                .filter(|&r| self.tree[r].id == id)
                .collect::<Vec<_>>()
        };
        if let Some(p) = self.popup {
            let r = of(p.id.with("panel"));
            if !r.is_empty() {
                return r;
            }
        }
        match self.modal {
            Some(m) => of(m.with("backdrop")),
            None => self.roots.iter().map(|r| r.0).collect(),
        }
    }

    fn walk(&self, i: usize, f: &mut impl FnMut(usize)) {
        if self.tree[i].style.has(flag::INERT) {
            return;
        }
        f(i);
        for k in Self::kids(&self.tree, i) {
            self.walk(k, f);
        }
    }

    /// What the keyboard can reach, in order. The box it stands on counts, even if that is out of order for a moment.
    fn focusable(&self) -> Vec<Id> {
        let mut out = Vec::new();
        for r in self.active_roots() {
            self.walk(r, &mut |i| {
                let n = &self.tree[i];
                if n.style.has(flag::FOCUS) || self.focus == Some(n.id) {
                    out.push(n.id);
                }
            });
        }
        out
    }

    fn main_scroll(&self) -> Option<(Id, Scroll)> {
        let mut out = None;
        for r in self.active_roots() {
            self.walk(r, &mut |i| {
                if out.is_none() && self.tree[i].style.has(flag::SCROLL) {
                    out = Some(self.tree[i].id);
                }
            });
        }
        out.and_then(|id| self.scrolls.iter().find(|s| s.0 == id).copied())
    }

    fn scroll_hovered(&mut self, by: f32) -> bool {
        let boxes: Vec<Id> = self
            .chain()
            .into_iter()
            .filter(|&i| self.tree[i].style.has(flag::SCROLL))
            .map(|i| self.tree[i].id)
            .collect();
        for id in boxes {
            if self.scroll_by(id, by) {
                if self
                    .popup
                    .is_some_and(|p| p.menu && !self.hover.contains(&p.id.with("panel")))
                {
                    self.close();
                }
                return true;
            }
        }
        false
    }

    fn scroll_by(&mut self, id: Id, by: f32) -> bool {
        let Some((_, s)) = self.scrolls.iter_mut().find(|s| s.0 == id) else {
            return false;
        };
        let to = (s.y + by).clamp(0.0, s.max);
        let moved = to != s.y;
        s.y = to;
        moved
    }

    /// Scrolls so that the box can be seen.
    fn show(&mut self, id: Id) {
        if let Some(i) = self.tree.iter().position(|n| n.id == id) {
            self.show_at(i);
        }
    }

    /// Scrolls so that the box at `i` can be seen.
    pub(crate) fn show_at(&mut self, mut i: usize) {
        let r = self.tree[i].rect;
        while i != NIL {
            let n = &self.tree[i];
            if n.style.has(flag::SCROLL) {
                let (view, id) = (n.rect, n.id);
                let by = if r.y < view.y + 40.0 {
                    r.y - view.y - 40.0
                } else if r.bottom() > view.bottom() - 40.0 {
                    r.bottom() - view.bottom() + 40.0
                } else {
                    0.0
                };
                self.scroll_by(id, by);
                return;
            }
            i = n.parent;
        }
    }

    // ---- a pass -----------------------------------------------------------------------------------------------------

    fn describe(&mut self, app: &mut dyn View) {
        self.fonts.next_frame();
        for pass in 0..6 {
            self.again = false;
            self.wake = None;
            self.tip = None;
            self.nodes.clear();
            self.new_roots.clear();
            self.modal_seen = None;
            if let Some(p) = &mut self.popup {
                p.seen = false;
            }
            let mut root = Style::col().w(self.size.0).bg(theme::BG);
            if self.framed {
                root = root.border(theme::BORDER);
            }
            let i = self.push(Id::NONE, root, Content::None, NIL);
            self.new_roots.push((i, Place::Window));
            let seen = self.pending.left;
            self.within(i, Id::NONE, |ui| app.view(ui));
            self.add_tip();
            // a panel whose button is gone closes
            if self.popup.is_some_and(|p| !p.seen) {
                self.close();
            }
            std::mem::swap(&mut self.tree, &mut self.nodes);
            std::mem::swap(&mut self.roots, &mut self.new_roots);
            self.lay_out();
            self.after_pass(seen);
            if !self.again || pass == 5 {
                break;
            }
        }
    }

    fn after_pass(&mut self, seen: Option<Id>) {
        let tree = &self.tree;
        self.scrolls.retain(|s| tree.iter().any(|n| n.id == s.0));
        // focus moves into and out of dialogs and panels
        if self.modal_seen != self.modal {
            if self.modal.is_none() {
                self.modal_back = self.popup.map_or(self.focus, |p| p.back);
            }
            self.modal = self.modal_seen;
            if self.modal.is_some() {
                self.popup = None;
                self.enter(true);
            } else {
                let back = self.modal_back.take();
                self.move_focus(back);
            }
            self.again = true;
        }
        if let Some(p) = &mut self.popup
            && std::mem::take(&mut p.fresh)
        {
            self.enter(true);
            self.again = true;
        }
        if let Some((key, mods)) = self.pending.key.take() {
            self.default_key(key, mods);
        }
        if self.pending.released {
            self.press = None;
            // now the window may get the height it was kept from
            self.again |= self.asked != self.size.1;
        }
        // what the focus left behind is for the next pass, unless this one has seen it
        let (left, left_text) = (self.pending.left.take(), self.pending.left_text.take());
        self.pending = Pending::default();
        if left != seen {
            self.pending.left = left;
            self.pending.left_text = left_text;
        }
        if self.pending.left.is_some() {
            self.again = true;
        }
        // the focus stays while its box is there, also when that is out of order for a moment
        if let Some(f) = self.focus
            && self.node(f).is_none()
        {
            let modal = self.modal.is_some();
            self.move_focus(None);
            if modal {
                self.enter(false);
            }
            self.again = true;
        }
        if self.find_hover() {
            self.again = true;
        }
    }

    /// The tooltip asked for in this pass, over everything else.
    fn add_tip(&mut self) {
        let Some((id, text, align)) = self.tip.take().filter(|_| self.popup.is_none()) else {
            return;
        };
        let style = Style::col()
            .max_w(theme::TOOLTIP)
            .pad2(10.0, 6.0)
            .radius(theme::RADIUS[0])
            .bg(theme::SURFACE)
            .border(theme::BORDER_STRONG)
            .shadow();
        self.over(Id::NONE, Place::Below(id, align, 8.0), style, None, |ui| {
            ui.text_wrap(&text, theme::SM, theme::TEXT);
        });
    }

    // ---- scrollbars -------------------------------------------------------------------------------------------------

    /// The scrollbar's thumb of a scrolling box, if there is anything to scroll.
    pub(crate) fn scroll_thumb(&self, i: usize) -> Option<Rect> {
        let n = &self.tree[i];
        let (_, s) = self.scrolls.iter().find(|s| s.0 == n.id)?;
        if s.max < 1.0 {
            return None;
        }
        let (room, wide) = (n.rect.h - 2.0 * BAR_GAP, 8.0);
        let h = (room * s.view / (s.view + s.max)).max(32.0);
        let y = n.rect.y + BAR_GAP + (room - h) * s.y / s.max;
        Some(Rect::new(n.rect.right() - wide - BAR_GAP, y, wide, h))
    }

    /// Whether the thumb of the scrolling box `id` is being dragged.
    pub(crate) fn thumb_held(&self, id: Id) -> bool {
        self.bar.is_some_and(|b| b.0 == id)
    }

    /// Starts to drag a scrollbar at the pointer, or jumps a page where there is no thumb. Returns whether there is one.
    fn grab_bar(&mut self) -> bool {
        let Some((x, y)) = self.pointer else {
            return false;
        };
        for i in self.chain() {
            let n = &self.tree[i];
            let Some(thumb) = n.style.has(flag::SCROLL).then(|| self.scroll_thumb(i)).flatten() else {
                continue;
            };
            if x < n.rect.right() - thumb.w - 2.0 * BAR_GAP {
                continue;
            }
            let id = n.id;
            if y < thumb.y || y >= thumb.bottom() {
                let page = n.rect.h * 0.875;
                self.scroll_by(id, if y < thumb.y { -page } else { page });
            } else {
                self.bar = Some((id, y - thumb.y));
            }
            return true;
        }
        false
    }

    fn drag_bar(&mut self) -> bool {
        let (Some((id, grip)), Some((_, y))) = (self.bar, self.pointer) else {
            return false;
        };
        let Some(i) = self.tree.iter().position(|n| n.id == id) else {
            return false;
        };
        let Some(thumb) = self.scroll_thumb(i) else {
            return false;
        };
        let view = self.tree[i].rect;
        let room = view.h - 2.0 * BAR_GAP - thumb.h;
        if let Some((_, s)) = self.scrolls.iter_mut().find(|s| s.0 == id) {
            s.y = ((y - grip - view.y - BAR_GAP) / room.max(1.0) * s.max).clamp(0.0, s.max);
        }
        true
    }

    /// Gives the focus to the first control of the open dialog or panel, or to the one marked for it.
    fn enter(&mut self, marked: bool) {
        let all = self.focusable();
        let first = all
            .iter()
            .find(|id| marked && self.node(**id).is_some_and(|n| n.style.has(flag::FIRST)))
            .or(all.first());
        self.move_focus(first.copied());
    }
}
