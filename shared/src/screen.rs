//! Covers every screen of the computer and listens to the keyboard and mouse.
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopHandle,
            channel::{Event as Told, Sender, channel},
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{
                wl_keyboard::WlKeyboard,
                wl_output::{Transform, WlOutput},
                wl_pointer::WlPointer,
                wl_seat::WlSeat,
                wl_shm::Format,
                wl_surface::WlSurface,
            },
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keymap, Keysym, Modifiers, RawModifiers},
        pointer::{
            CursorIcon, PointerData, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec,
            ThemedPointer,
        },
    },
    session_lock::{
        SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
        SessionLockSurfaceConfigure,
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use zeroize::Zeroize as _;

use crate::{
    asking::{Answers, Heard, Kind, Teller},
    brush::Brush,
    face::{Action, Face, Mood},
    ground::Ground,
    news::{News, Wire},
    secret::Secret,
};

type Problem = Box<dyn std::error::Error>;

/// Text that was typed and forgotten goes away.
const FORGOTTEN: Duration = Duration::from_secs(30);
/// Between two tries when nobody was asked anything.
const PAUSE: Duration = Duration::from_secs(3);
const PASSWORD: &str = "Password";
const NOT_RIGHT: &str = "That was not right. Try again.";
const NOT_CHECKED: &str = "The password can’t be checked right now.";

/// The left button of a mouse.
const LEFT: u32 = 0x110;

/// What keeps everything else away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// The window manager shows nothing else until the screen is unlocked.
    Lock,
    /// The top of a desktop that has nothing else, for signing in.
    Top,
}

/// What comes after something was chosen.
pub enum Done {
    Nothing,
    /// Another person has to be asked.
    Again,
    /// It did not work, for this reason.
    Failed(String),
}

/// The program behind the screen. It knows who is asked, and who decides.
pub trait Host {
    /// Fills in the name of the person and what can be chosen.
    fn dress(&self, face: &mut Face);

    /// The file with the soft picture behind everything.
    fn ground(&self) -> Option<PathBuf> {
        None
    }

    /// Where the desktop says what it plays and what arrived.
    fn news(&self) -> Option<PathBuf> {
        None
    }

    /// Starts one try. When what it returns is dropped, the try ends.
    fn start(&mut self, teller: Teller) -> io::Result<Box<dyn Answers>>;

    /// The person is the right one. The screen ends after this.
    fn welcome(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn act(&mut self, _: Action) -> Done {
        Done::Nothing
    }
}

enum Holder {
    Lock(SessionLock),
    Top(LayerShell),
}

enum Sheet {
    Lock(SessionLockSurface),
    Top(LayerSurface),
}

impl Sheet {
    fn surface(&self) -> &WlSurface {
        match self {
            Self::Lock(surface) => surface.wl_surface(),
            Self::Top(surface) => surface.wl_surface(),
        }
    }
}

/// One screen of the computer.
struct Page {
    output: WlOutput,
    sheet: Sheet,
    /// Where it can be clicked.
    places: Vec<(egui::Rect, Action)>,
    brush: Brush,
    /// Not known until the window manager says it.
    size: Option<(u32, u32)>,
    scale: i32,
    dirty: bool,
}

struct Screen {
    connection: Connection,
    queue: QueueHandle<Self>,
    handle: LoopHandle<'static, Self>,
    registry: RegistryState,
    compositor: CompositorState,
    outputs: OutputState,
    seats: SeatState,
    shm: Shm,
    pool: SlotPool,
    holder: Holder,
    pages: Vec<Page>,
    keyboard: Option<WlKeyboard>,
    pointer: Option<ThemedPointer<PointerData>>,
    /// The mouse button went down on this.
    pressed: Option<Action>,
    layouts: Vec<String>,
    control: bool,
    shift: bool,

    host: Box<dyn Host>,
    ground: Option<Ground>,
    wire: Option<Wire>,
    face: Face,
    secret: Secret,
    typed: Instant,
    current: Option<Box<dyn Answers>>,
    number: u64,
    /// Somebody waits for an answer.
    asked: Option<Kind>,
    /// Something was answered during this try.
    answered: bool,
    told: Sender<(u64, Heard)>,
    end: Option<Result<(), &'static str>>,
}

/// Covers the screens, and returns once the right person is there.
pub fn run(cover: Cover, host: Box<dyn Host>) -> Result<(), Problem> {
    let connection = Connection::connect_to_env()?;
    let (globals, events) = registry_queue_init(&connection)?;
    let queue: QueueHandle<Screen> = events.handle();
    let mut event_loop: EventLoop<Screen> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    let shm = Shm::bind(&globals, &queue)?;
    let (told, hear) = channel();
    let holder = match cover {
        Cover::Lock => Holder::Lock(SessionLockState::new(&globals, &queue).lock(&queue)?),
        Cover::Top => Holder::Top(LayerShell::bind(&globals, &queue)?),
    };
    // The language of the date is set here, before a second thread starts.
    let (time, date) = crate::person::now();
    let mut face = Face {
        time,
        date,
        ask: PASSWORD.into(),
        ..Face::default()
    };
    host.dress(&mut face);
    let ground = host.ground().and_then(|path| match Ground::read(&path) {
        Ok(ground) => Some(ground),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("The picture cannot be used: {error}");
            }
            None
        }
    });
    let mut state = Screen {
        connection: connection.clone(),
        handle: handle.clone(),
        registry: RegistryState::new(&globals),
        compositor: CompositorState::bind(&globals, &queue)?,
        outputs: OutputState::new(&globals, &queue),
        seats: SeatState::new(&globals, &queue),
        pool: SlotPool::new(4096, &shm)?,
        shm,
        holder,
        queue,
        pages: Vec::new(),
        keyboard: None,
        pointer: None,
        pressed: None,
        layouts: Vec::new(),
        control: false,
        shift: false,
        host,
        ground,
        wire: None,
        face,
        secret: Secret::new(),
        typed: Instant::now(),
        current: None,
        number: 0,
        asked: None,
        answered: false,
        told,
        end: None,
    };
    WaylandSource::new(connection, events).insert(handle.clone())?;
    handle.insert_source(hear, |told, (), state| {
        if let Told::Msg((number, heard)) = told {
            state.heard(number, heard);
        }
    })?;
    handle.insert_source(Timer::immediate(), |_, _, state| {
        TimeoutAction::ToDuration(state.tick())
    })?;
    state.start();
    if let Some(place) = state.host.news() {
        let (tell, arrived) = channel();
        handle.insert_source(arrived, |news, (), state| {
            if let Told::Msg(news) = news {
                state.arrived(news);
            }
        })?;
        match Wire::follow(place, move |news| tell.send(news).is_ok()) {
            Ok(wire) => state.wire = Some(wire),
            Err(error) => eprintln!("Nothing from the desktop can be shown: {error}"),
        }
    }
    loop {
        event_loop.dispatch(None, &mut state)?;
        if let Some(end) = state.end {
            return end.map_err(Into::into);
        }
        state.paint()?;
    }
}

impl Screen {
    /// Shows the time, and returns how long it stays right.
    fn tick(&mut self) -> Duration {
        let (time, date) = crate::person::now();
        self.change(|face| (face.time, face.date) = (time, date));
        if self.typed.elapsed() > FORGOTTEN && self.face.mood != Mood::Checking {
            self.secret.clear();
            self.count();
        }
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let into = since.map_or(0, |since| since.as_millis() as u64 % 60_000);
        Duration::from_millis(60_010 - into)
    }

    fn change(&mut self, change: impl FnOnce(&mut Face)) {
        let before = self.face.clone();
        change(&mut self.face);
        if self.face != before {
            for page in &mut self.pages {
                page.dirty = true;
            }
        }
    }

    fn arrived(&mut self, news: News) {
        self.change(|face| {
            face.news = news;
            // The keyboard goes back to the field when its button is gone.
            if let Some(focus) = face.focus
                && !face.actions().contains(&focus)
            {
                face.focus = None;
            }
        });
    }

    fn count(&mut self) {
        let letters = self.secret.letters();
        let open = (self.asked == Some(Kind::Shown))
            .then(|| String::from_utf8_lossy(self.secret.bytes()).into_owned());
        self.change(|face| (face.letters, face.open) = (letters, open));
    }

    fn start(&mut self) {
        self.number += 1;
        self.asked = None;
        self.answered = false;
        let teller = Teller::new(self.told.clone(), self.number);
        self.current = match self.host.start(teller) {
            Ok(current) => Some(current),
            Err(error) => {
                eprintln!("The password cannot be checked: {error}");
                self.failed(NOT_CHECKED.into());
                self.start_later();
                None
            }
        };
    }

    fn start_later(&mut self) {
        self.current = None;
        let added = self
            .handle
            .insert_source(Timer::from_duration(PAUSE), |_, _, state| {
                state.start();
                TimeoutAction::Drop
            });
        if added.is_err() {
            // The window manager starts this program again.
            self.end = Some(Err("there is no timer for the next try"));
        }
    }

    fn failed(&mut self, text: String) {
        self.secret.clear();
        self.change(|face| face.mood = Mood::Wrong(text));
        self.count();
    }

    fn heard(&mut self, number: u64, heard: Heard) {
        if number != self.number {
            return;
        }
        match heard {
            Heard::Said(kind, text) if kind.asks() => {
                self.asked = Some(kind);
                if self.face.mood == Mood::Checking {
                    // One more question. The answer to the last one is sent,
                    // and would become a part of the next.
                    self.secret.clear();
                }
                let ask = if text.is_empty() || text.to_lowercase().contains("password") {
                    PASSWORD.to_owned()
                } else {
                    text.trim_end_matches(':').to_owned()
                };
                self.change(|face| {
                    face.ask = ask;
                    if face.mood == Mood::Checking {
                        // It wants to know one more thing.
                        face.mood = Mood::Ready;
                    }
                });
                self.count();
            }
            Heard::Said(Kind::Wrong, text) => self.change(|face| face.mood = Mood::Wrong(text)),
            Heard::Said(_, text) => self.change(|face| face.note = text),
            Heard::Ended(true) => self.open(),
            Heard::Ended(false) => {
                let said = match &self.face.mood {
                    Mood::Wrong(text) => Some(text.clone()),
                    _ => None,
                };
                let own = if self.answered {
                    NOT_RIGHT
                } else {
                    NOT_CHECKED
                };
                self.failed(said.unwrap_or_else(|| own.into()));
                self.change(|face| face.note.clear());
                if self.answered {
                    self.start();
                } else {
                    self.start_later();
                }
            }
        }
    }

    fn open(&mut self) {
        self.secret.clear();
        if let Err(text) = self.host.welcome() {
            self.failed(text);
            return self.start_later();
        }
        let Holder::Lock(lock) = &self.holder else {
            self.end = Some(Ok(()));
            return;
        };
        lock.unlock();
        // The program may only end after the window manager has heard it.
        self.end = Some(match self.connection.roundtrip() {
            Ok(_) => Ok(()),
            Err(_) => Err("the window manager did not answer"),
        });
    }

    fn act(&mut self, action: Action) {
        if let Action::Song(press) = action {
            if let Some(wire) = &self.wire {
                wire.press(press);
            }
            return;
        }
        let power = matches!(action, Action::Sleep | Action::Restart | Action::ShutDown);
        if self.face.mood == Mood::Checking && !power {
            return;
        }
        match self.host.act(action) {
            Done::Nothing => {
                let mut face = self.face.clone();
                self.host.dress(&mut face);
                self.change(|own| *own = face);
            }
            Done::Again => {
                self.secret.clear();
                self.current = None;
                let mut face = Face {
                    mood: Mood::Ready,
                    ask: PASSWORD.into(),
                    note: String::new(),
                    ..self.face.clone()
                };
                self.host.dress(&mut face);
                self.change(|own| *own = face);
                self.start();
                self.count();
            }
            Done::Failed(text) => self.change(|face| face.mood = Mood::Wrong(text)),
        }
    }

    /// Goes to the next thing that can be chosen, or back to the field.
    fn step(&mut self, back: bool) {
        let mut all = vec![None];
        all.extend(self.face.actions().into_iter().map(Some));
        let at = all.iter().position(|own| *own == self.face.focus);
        let next = at.unwrap_or(0) + if back { all.len() - 1 } else { 1 };
        let focus = all[next % all.len()];
        self.change(|face| face.focus = focus);
    }

    fn submit(&mut self) {
        let Some(kind) = self.asked else {
            return;
        };
        let password = self.face.ask == PASSWORD;
        if password && kind == Kind::Hidden && self.secret.letters() == 0 {
            return;
        }
        let sent = self
            .current
            .as_mut()
            .map(|current| current.answer(&self.secret));
        self.asked = None;
        self.answered = true;
        if !matches!(sent, Some(Ok(()))) {
            // The end of this try is on its way, and starts the next one.
            eprintln!("The answer did not reach the check");
        }
        self.change(|face| face.mood = Mood::Checking);
    }

    fn key(&mut self, event: KeyEvent) {
        self.typed = Instant::now();
        let mut text = event.utf8.unwrap_or_default();
        if self.face.mood != Mood::Checking {
            self.press(event.keysym, &text);
        }
        text.zeroize();
    }

    fn press(&mut self, key: Keysym, text: &str) {
        match (key, self.face.focus) {
            (Keysym::Tab, _) if !self.shift => return self.step(false),
            (Keysym::Tab | Keysym::ISO_Left_Tab, _) => return self.step(true),
            (Keysym::Up, _) if self.face.people => return self.act(Action::PersonBefore),
            (Keysym::Down, _) if self.face.people => return self.act(Action::PersonAfter),
            (Keysym::Return | Keysym::KP_Enter | Keysym::space, Some(action)) => {
                return self.act(action);
            }
            // Everything else is meant for the field.
            (_, Some(_)) => self.change(|face| face.focus = None),
            _ => {}
        }
        match key {
            Keysym::Return | Keysym::KP_Enter => return self.submit(),
            Keysym::Escape => self.secret.clear(),
            Keysym::BackSpace if self.control => self.secret.clear(),
            Keysym::BackSpace => self.secret.pop(),
            Keysym::u | Keysym::U if self.control => self.secret.clear(),
            _ if self.control || text.is_empty() || text.chars().any(char::is_control) => return,
            _ => {
                self.secret.push(text);
            }
        }
        self.change(|face| face.mood = Mood::Ready);
        self.count();
    }

    fn add_page(&mut self, output: WlOutput) {
        if self.pages.iter().any(|page| page.output == output) {
            return;
        }
        let surface = self.compositor.create_surface(&self.queue);
        let sheet = match &self.holder {
            Holder::Lock(lock) => {
                Sheet::Lock(lock.create_lock_surface(surface, &output, &self.queue))
            }
            Holder::Top(shell) => {
                let (name, output) = (Some("sign-in"), Some(&output));
                let sheet =
                    shell.create_layer_surface(&self.queue, surface, Layer::Top, name, output);
                sheet.set_anchor(Anchor::all());
                // It also goes under everything that keeps an edge free.
                sheet.set_exclusive_zone(-1);
                sheet.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                sheet.commit();
                Sheet::Top(sheet)
            }
        };
        let scale = self
            .outputs
            .info(&output)
            .map_or(1, |info| info.scale_factor);
        self.pages.push(Page {
            output,
            sheet,
            places: Vec::new(),
            brush: Brush::new(),
            size: None,
            scale: scale.max(1),
            dirty: true,
        });
    }

    fn paint(&mut self) -> Result<(), Problem> {
        for page in self.pages.iter_mut().filter(|page| page.dirty) {
            let Some((width, height)) = page.size else {
                continue;
            };
            page.dirty = false;
            let [width, height] = [width, height].map(|side| side as i32 * page.scale);
            let (buffer, out) =
                self.pool
                    .create_buffer(width, height, width * 4, Format::Xrgb8888)?;
            let size = [width as usize, height as usize];
            let out = &mut out[..size[0] * size[1] * 4];
            page.places = page.brush.draw(
                &self.face,
                self.ground.as_ref(),
                size,
                page.scale as f32,
                out,
            );
            let surface = page.sheet.surface();
            surface.set_buffer_scale(page.scale);
            buffer.attach_to(surface)?;
            surface.damage_buffer(0, 0, width, height);
            surface.commit();
        }
        Ok(())
    }

    fn page(&mut self, surface: &WlSurface) -> Option<&mut Page> {
        let mut pages = self.pages.iter_mut();
        pages.find(|page| page.sheet.surface() == surface)
    }

    fn resized(&mut self, surface: &WlSurface, (width, height): (u32, u32)) {
        if let Some(page) = self.page(surface) {
            page.size = (width > 0 && height > 0).then_some((width, height));
            page.dirty = true;
        }
    }
}

impl SessionLockHandler for Screen {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {}

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.end = Some(Err("another program has locked the screen"));
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _: u32,
    ) {
        self.resized(surface.wl_surface(), configure.new_size);
    }
}

impl LayerShellHandler for Screen {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let gone = layer.wl_surface();
        self.pages.retain(|page| page.sheet.surface() != gone);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.resized(layer.wl_surface(), configure.new_size);
    }
}

impl PointerHandler for Screen {
    fn pointer_frame(
        &mut self,
        connection: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let (x, y) = event.position;
            let at = egui::pos2(x as f32, y as f32);
            let under = self.page(&event.surface).and_then(|page| {
                let mut places = page.places.iter();
                places
                    .find(|(place, _)| place.contains(at))
                    .map(|(_, action)| *action)
            });
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    if let Some(pointer) = &self.pointer {
                        // Without a picture for it the mouse still works.
                        let _ = pointer.set_cursor(connection, CursorIcon::Default);
                    }
                    self.change(|face| face.hover = under);
                }
                PointerEventKind::Motion { .. } => self.change(|face| face.hover = under),
                PointerEventKind::Leave { .. } => {
                    self.pressed = None;
                    self.change(|face| face.hover = None);
                }
                PointerEventKind::Press { button: LEFT, .. } => {
                    self.pressed = under;
                    self.change(|face| face.focus = None);
                }
                PointerEventKind::Release { button: LEFT, .. } => {
                    if let Some(action) = self.pressed.take()
                        && under == Some(action)
                    {
                        self.act(action);
                    }
                }
                _ => {}
            }
        }
    }
}

impl OutputHandler for Screen {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.add_page(output);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.pages.retain(|page| page.output != output);
    }
}

impl CompositorHandler for Screen {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        scale: i32,
    ) {
        if let Some(page) = self.page(surface)
            && page.scale != scale.max(1)
        {
            page.scale = scale.max(1);
            page.dirty = true;
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl SeatHandler for Screen {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        queue: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let again = Box::new(|state: &mut Self, _: &WlKeyboard, event| state.key(event));
            let handle = self.handle.clone();
            let keyboard = self
                .seats
                .get_keyboard_with_repeat(queue, &seat, None, handle, again);
            match keyboard {
                Ok(keyboard) => self.keyboard = Some(keyboard),
                Err(error) => eprintln!("The keyboard cannot be used: {error}"),
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            let surface = self.compositor.create_surface(queue);
            let shm = self.shm.wl_shm().clone();
            let theme = ThemeSpec::default();
            let pointer = self
                .seats
                .get_pointer_with_theme(queue, &seat, &shm, surface, theme);
            match pointer {
                Ok(pointer) => self.pointer = Some(pointer),
                Err(error) => eprintln!("The mouse cannot be used: {error}"),
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
        }
        if capability == Capability::Pointer {
            self.pointer = None;
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl KeyboardHandler for Screen {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        layout: u32,
    ) {
        self.control = modifiers.ctrl;
        self.shift = modifiers.shift;
        let several = self.layouts.len() > 1;
        let layout = self.layouts.get(layout as usize).filter(|_| several);
        let layout = layout.cloned().unwrap_or_default();
        self.change(|face| (face.caps, face.layout) = (modifiers.caps_lock, layout));
    }

    fn update_keymap(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        keymap: Keymap<'_>,
    ) {
        self.layouts = layouts(&keymap.as_string());
    }
}

/// The languages of a keyboard, from a line such as
/// `xkb_symbols "pc+se+us(intl):2+inet(evdev)" {`.
fn layouts(keymap: &str) -> Vec<String> {
    let mut lines = keymap.lines();
    let line = lines.find_map(|line| line.trim().strip_prefix("xkb_symbols \""));
    let names = line.and_then(|line| line.split('"').next());
    let mut found: Vec<(u32, String)> = Vec::new();
    for (index, part) in names.unwrap_or_default().split('+').enumerate() {
        let (name, group) = part.split_once(':').unwrap_or((part, "1"));
        let Ok(group) = group.parse() else { continue };
        let name = name.split('(').next().unwrap_or_default().to_uppercase();
        // The first part names the keys that all languages share.
        if index > 0 && !found.iter().any(|(own, _)| *own == group) {
            found.push((group, name));
        }
    }
    found.sort();
    found.into_iter().map(|(_, name)| name).collect()
}

impl ShmHandler for Screen {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Screen {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_compositor!(Screen);
smithay_client_toolkit::delegate_keyboard!(Screen);
smithay_client_toolkit::delegate_layer!(Screen);
smithay_client_toolkit::delegate_output!(Screen);
smithay_client_toolkit::delegate_pointer!(Screen);
smithay_client_toolkit::delegate_registry!(Screen);
smithay_client_toolkit::delegate_seat!(Screen);
smithay_client_toolkit::delegate_session_lock!(Screen);
smithay_client_toolkit::delegate_shm!(Screen);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_languages_of_the_keyboard_are_found() {
        let keymap = |names: &str| {
            format!("xkb_keymap {{\nxkb_types \"complete\" {{}};\nxkb_symbols \"{names}\" {{\n}}")
        };
        let of = |names| layouts(&keymap(names));
        assert_eq!(of("pc+se+inet(evdev)"), ["SE"]);
        assert_eq!(
            of("pc+se+us(intl):2+group(alt_shift_toggle)+inet(evdev)"),
            ["SE", "US"]
        );
        assert_eq!(of("pc+us:1+ru:2+level3(ralt_switch):1"), ["US", "RU"]);
        assert!(layouts("nothing").is_empty());
    }
}
