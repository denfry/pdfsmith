//! Системные диалоги файлов по схеме «запрос → ответ».
//!
//! На ПК диалог модальный (`rfd`), ответ готов сразу. На Android выбор идёт
//! через системный экран и приходит позже, из оболочки. Чтобы у приложения был
//! один путь, оно в обоих случаях оставляет запрос с меткой «зачем» и забирает
//! ответ из [`Dialogs::poll`] в начале кадра.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::platform;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    OpenFile,
    OpenFiles,
    SaveFile,
    Folder,
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub name: String,
    /// Расширения без точки, строчными.
    pub exts: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub kind: Kind,
    pub filters: Vec<Filter>,
    /// Папка, с которой начать.
    pub dir: Option<PathBuf>,
    /// Предлагаемое имя файла (для сохранения).
    pub file_name: Option<String>,
}

impl Request {
    pub fn new(kind: Kind) -> Self {
        Request { kind, filters: Vec::new(), dir: None, file_name: None }
    }

    pub fn filter(mut self, name: &str, exts: &[&str]) -> Self {
        self.filters.push(Filter { name: name.to_string(), exts: exts.iter().map(|e| e.to_string()).collect() });
        self
    }

    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// Начать с папки, где лежит `file`.
    pub fn beside(mut self, file: Option<&Path>) -> Self {
        if let Some(dir) = file.and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()) {
            self.dir = Some(dir.to_path_buf());
        }
        self
    }
}

/// Очередь диалогов; `P` — метка «зачем спрашивали».
pub struct Dialogs<P> {
    next_id: u64,
    waiting: Vec<(u64, P)>,
    ready: VecDeque<(P, Vec<PathBuf>)>,
}

impl<P> Default for Dialogs<P> {
    fn default() -> Self {
        Dialogs { next_id: 1, waiting: Vec::new(), ready: VecDeque::new() }
    }
}

impl<P> Dialogs<P> {
    pub fn request(&mut self, purpose: P, req: Request) {
        self.request_with(platform::host(), purpose, req);
    }

    fn request_with(&mut self, host: Option<Arc<dyn platform::Host>>, purpose: P, req: Request) {
        match host {
            Some(host) => {
                let id = self.next_id;
                self.next_id += 1;
                self.waiting.push((id, purpose));
                host.pick(id, &req);
            }
            None => self.finish(purpose, native(&req)),
        }
    }

    /// Ответ оболочки на запрос `id`. Пустой список — отмена.
    pub fn resolve(&mut self, id: u64, paths: Vec<PathBuf>) {
        if let Some(i) = self.waiting.iter().position(|(w, _)| *w == id) {
            let (_, purpose) = self.waiting.swap_remove(i);
            self.finish(purpose, paths);
        }
    }

    fn finish(&mut self, purpose: P, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.ready.push_back((purpose, paths));
        }
    }

    /// Следующий готовый ответ: метка и непустой список путей.
    pub fn poll(&mut self) -> Option<(P, Vec<PathBuf>)> {
        self.ready.pop_front()
    }
}

#[cfg(not(target_os = "android"))]
fn native(req: &Request) -> Vec<PathBuf> {
    let mut d = rfd::FileDialog::new();
    for f in &req.filters {
        d = d.add_filter(f.name.as_str(), &f.exts);
    }
    if let Some(dir) = &req.dir {
        d = d.set_directory(dir);
    }
    if let Some(name) = &req.file_name {
        d = d.set_file_name(name.as_str());
    }
    match req.kind {
        Kind::OpenFile => d.pick_file().into_iter().collect(),
        Kind::OpenFiles => d.pick_files().unwrap_or_default(),
        Kind::SaveFile => d.save_file().into_iter().collect(),
        Kind::Folder => d.pick_folder().into_iter().collect(),
    }
}

/// На Android диалоги показывает только оболочка.
#[cfg(target_os = "android")]
fn native(_req: &Request) -> Vec<PathBuf> {
    log::error!("диалог файлов недоступен: оболочка Android не зарегистрирована");
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Recorder(Mutex<Vec<(u64, Kind)>>);

    impl platform::Host for Recorder {
        fn pick(&self, id: u64, req: &Request) {
            self.0.lock().unwrap().push((id, req.kind));
        }
    }

    #[test]
    fn request_builder_keeps_filters_and_start_dir() {
        let r = Request::new(Kind::SaveFile)
            .filter("PDF", &["pdf"])
            .file_name("a.pdf")
            .beside(Some(Path::new("dir/sub/doc.pdf")));
        assert_eq!(r.filters[0].exts, ["pdf"]);
        assert_eq!(r.file_name.as_deref(), Some("a.pdf"));
        assert_eq!(r.dir.as_deref(), Some(Path::new("dir/sub")));
        // У файла без папки начальной папки нет.
        assert!(Request::new(Kind::OpenFile).beside(Some(Path::new("doc.pdf"))).dir.is_none());
    }

    /// Ответы оболочки приходят позже и в любом порядке; отмена ничего не отдаёт.
    #[test]
    fn host_answers_resolve_by_id() {
        let host = Arc::new(Recorder(Mutex::new(Vec::new())));
        let via = || Some(host.clone() as Arc<dyn platform::Host>);
        let mut d: Dialogs<&str> = Dialogs::default();
        d.request_with(via(), "open", Request::new(Kind::OpenFile));
        d.request_with(via(), "save", Request::new(Kind::SaveFile));
        d.request_with(via(), "cancelled", Request::new(Kind::Folder));
        let asked = host.0.lock().unwrap().clone();
        assert_eq!(asked.iter().map(|a| a.1).collect::<Vec<_>>(), [Kind::OpenFile, Kind::SaveFile, Kind::Folder]);
        assert!(d.poll().is_none(), "до ответа оболочки результата нет");

        d.resolve(asked[1].0, vec![PathBuf::from("out.pdf")]);
        d.resolve(asked[2].0, Vec::new());
        d.resolve(asked[0].0, vec![PathBuf::from("in.pdf")]);
        d.resolve(asked[0].0, vec![PathBuf::from("twice.pdf")]);
        assert_eq!(d.poll(), Some(("save", vec![PathBuf::from("out.pdf")])));
        assert_eq!(d.poll(), Some(("open", vec![PathBuf::from("in.pdf")])));
        assert!(d.poll().is_none(), "отмена и повторный ответ ничего не дают");
    }
}
