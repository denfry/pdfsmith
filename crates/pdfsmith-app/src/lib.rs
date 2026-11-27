//! pdfsmith — просмотр, редактирование и конвертация PDF.
//!
//! Общая часть приложения: состояние, интерфейс и рендер-поток. Запускают её
//! две оболочки — `pdfsmith.exe` (`main.rs`, Windows) и `pdfsmith-android`
//! (Android). Всё платформенное оболочка отдаёт через [`platform`].

pub mod app;
mod convert_ui;
mod default_app;
mod devshot;
pub mod dialogs;
mod home;
mod office;
pub mod platform;
mod print;
mod print_ui;
mod render_thread;
mod settings;
mod settings_ui;
mod sign_ui;
mod tables;
pub mod theme;
mod updates;
