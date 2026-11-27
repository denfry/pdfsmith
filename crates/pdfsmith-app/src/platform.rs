//! Связь с оболочкой платформы.
//!
//! На ПК оболочки нет: диалоги показывает `rfd`, пути берутся из переменных
//! окружения Windows. На Android оболочка (крейт `pdfsmith-android`)
//! регистрирует [`Host`] и присылает [`HostEvent`]: выбранные файлы, документ
//! из «Открыть с помощью», текст с экранной клавиатуры.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use eframe::egui;

use crate::dialogs::Request;

/// Что умеет оболочка. Методы зовутся из потока интерфейса и не должны блокировать его.
pub trait Host: Send + Sync {
    /// Показать системный диалог. Ответ — [`HostEvent::Picked`] с тем же `id`;
    /// пустой список путей означает отмену.
    fn pick(&self, id: u64, req: &Request);
    /// Приложение дописало файлы (сохранение, экспорт): оболочка переносит их
    /// туда, куда их выбрал пользователь.
    fn files_written(&self) {}
    /// Показать или скрыть экранную клавиатуру.
    fn set_keyboard(&self, _visible: bool) {}
    /// Отдать текст в системное «Поделиться».
    fn share_text(&self, _subject: &str, _text: &str) {}
    /// Журнал работы приложения — для экрана диагностики.
    fn log_text(&self) -> Option<String> {
        None
    }
}

/// Событие от оболочки; разбирается в начале кадра.
pub enum HostEvent {
    Picked { id: u64, paths: Vec<PathBuf> },
    /// Открыть документ, пришедший из другого приложения.
    Open(PathBuf),
    /// Сообщение пользователю; `error` — показать как ошибку.
    Notice { text: String, error: bool },
    /// Системная кнопка «Назад».
    Back,
}

/// Папки данных, если оболочка задаёт их сама (на Android нет `%APPDATA%`).
#[derive(Clone)]
pub struct Dirs {
    /// Настройки.
    pub config: PathBuf,
    /// Дисковый кэш тайлов.
    pub cache: PathBuf,
    /// Шрифты с кириллицей: для интерфейса и для текста, добавляемого в PDF.
    pub fonts: Vec<PathBuf>,
}

#[derive(Default)]
struct State {
    host: Option<Arc<dyn Host>>,
    dirs: Option<Dirs>,
    events: VecDeque<HostEvent>,
    input: Vec<egui::Event>,
    waker: Option<egui::Context>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Блокировка не отравляется паникой: состояние — простые очереди.
fn lock() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(lock().get_or_insert_with(State::default))
}

/// Регистрирует оболочку. Зовётся до запуска интерфейса.
pub fn install(host: Arc<dyn Host>, dirs: Dirs) {
    with(|s| {
        s.host = Some(host);
        s.dirs = Some(dirs);
    });
}

pub fn host() -> Option<Arc<dyn Host>> {
    with(|s| s.host.clone())
}

pub fn dirs() -> Option<Dirs> {
    with(|s| s.dirs.clone())
}

/// Контекст, который нужно будить, когда оболочка что-то прислала.
pub fn set_waker(ctx: egui::Context) {
    with(|s| s.waker = Some(ctx));
}

fn wake(ctx: Option<egui::Context>) {
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

/// Событие от оболочки; можно звать из любого потока.
pub fn post(ev: HostEvent) {
    wake(with(|s| {
        s.events.push_back(ev);
        s.waker.clone()
    }));
}

/// Ввод от оболочки (текст экранной клавиатуры); попадает в ближайший кадр.
pub fn post_input(ev: egui::Event) {
    wake(with(|s| {
        s.input.push(ev);
        s.waker.clone()
    }));
}

pub(crate) fn take_events() -> Vec<HostEvent> {
    with(|s| s.events.drain(..).collect())
}

pub(crate) fn take_input() -> Vec<egui::Event> {
    with(|s| std::mem::take(&mut s.input))
}

/// Байты первого доступного шрифта оболочки.
pub(crate) fn host_font() -> Option<Vec<u8>> {
    dirs()?.fonts.iter().find_map(|p| std::fs::read(p).ok())
}
