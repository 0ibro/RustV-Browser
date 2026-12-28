#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(not(windows))]
compile_error!("RustV Core currently targets Windows only.");

use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, ffi::c_void, fs,
    path::PathBuf,
    process::{Child, Command},
    ptr,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

type Bool = i32;
type Handle = *mut c_void;
type Hwnd = *mut c_void;
type LParam = isize;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
const PROCESS_SET_INFORMATION: u32 = 0x0200;
const NORMAL_PRIORITY_CLASS: u32 = 0x0020;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
const PROCESS_MEMORY_PRIORITY_CLASS: i32 = 0;
const MEMORY_PRIORITY_VERY_LOW: u32 = 1;
const MEMORY_PRIORITY_NORMAL: u32 = 5;
const MAX_PATH: usize = 260;

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32, cnt_usage: u32, process_id: u32, default_heap_id: usize,
    module_id: u32, thread_count: u32, parent_process_id: u32,
    base_priority: i32, flags: u32, exe_file: [u16; MAX_PATH],
}
#[repr(C)]
struct ProcessMemoryPriorityInformation { memory_priority: u32 }

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn OpenProcess(access: u32, inherit: Bool, process_id: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> Bool;
    fn SetPriorityClass(process: Handle, priority_class: u32) -> Bool;
    fn SetProcessInformation(process: Handle, information_class: i32, information: *const c_void, information_size: u32) -> Bool;
}
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: Option<unsafe extern "system" fn(Hwnd, LParam) -> Bool>, param: LParam) -> Bool;
    fn IsWindowVisible(window: Hwnd) -> Bool;
    fn GetWindowThreadProcessId(window: Hwnd, process_id: *mut u32) -> u32;
    fn GetForegroundWindow() -> Hwnd;
    fn MessageBoxW(window: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Profile { id: String, name: String, path: String, created: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserSettings { last_profile_id: String }

struct ProfileStore {
    profiles_root: PathBuf,
    registry_file: PathBuf,
    settings_file: PathBuf,
    profiles: Vec<Profile>,
    settings: UserSettings,
}
impl ProfileStore {
    fn open() -> Result<Self, String> {
        let app_data = env::var_os("APPDATA").map(PathBuf::from)
            .ok_or("Windows не вернула путь AppData для текущего пользователя.")?;
        let root = app_data.join("RustV").join("Chromium");
        let profiles_root = root.join("Profiles");
        fs::create_dir_all(&profiles_root).map_err(|e| format!("Не удалось создать папку профилей: {e}"))?;
        let registry_file = root.join("profiles.json");
        let settings_file = root.join("settings.json");
        let mut profiles = if registry_file.is_file() {
            let bytes = fs::read(&registry_file).map_err(|e| format!("Не удалось прочитать profiles.json: {e}"))?;
            serde_json::from_slice::<Vec<Profile>>(&bytes).map_err(|e| format!("Список профилей повреждён: {e}"))?
        } else { Vec::new() };
        let safe_root = fs::canonicalize(&profiles_root).map_err(|e| format!("Не удалось проверить папку профилей: {e}"))?;
        profiles.retain(|profile| {
            let path = PathBuf::from(&profile.path);
            path.is_dir() && fs::canonicalize(path)
                .map(|resolved| resolved.starts_with(&safe_root) && resolved != safe_root)
                .unwrap_or(false)
        });
        let settings = fs::read(&settings_file).ok()
            .and_then(|bytes| serde_json::from_slice::<UserSettings>(&bytes).ok())
            .unwrap_or_default();
        let mut store = Self { profiles_root, registry_file, settings_file, profiles, settings };
        if store.profiles.is_empty() { store.create_profile("Основной")?; }
        else { store.save_profiles()?; }
        Ok(store)
    }
    fn save_profiles(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.profiles).map_err(|e| format!("Не удалось подготовить список профилей: {e}"))?;
        fs::write(&self.registry_file, bytes).map_err(|e| format!("Не удалось сохранить профили: {e}"))
    }
    fn save_settings(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.settings).map_err(|e| format!("Не удалось подготовить настройки: {e}"))?;
        fs::write(&self.settings_file, bytes).map_err(|e| format!("Не удалось сохранить настройки: {e}"))
    }
    fn create_profile(&mut self, name: &str) -> Result<usize, String> {
        let name = clean_profile_name(name)?;
        self.ensure_unique_name(&name, None)?;
        let id = Uuid::new_v4().simple().to_string();
        let path = self.profiles_root.join(format!("profile-{id}"));
        fs::create_dir_all(&path).map_err(|e| format!("Не удалось создать профиль: {e}"))?;
        let created = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().to_string();
        self.profiles.push(Profile { id, name, path: path.to_string_lossy().into_owned(), created });
        if let Err(error) = self.save_profiles() {
            self.profiles.pop();
            let _ = fs::remove_dir(&path);
            return Err(error);
        }
        Ok(self.profiles.len() - 1)
    }
    fn rename_profile(&mut self, index: usize, name: &str) -> Result<(), String> {
        let id = self.profiles.get(index).ok_or("Сначала выберите профиль.")?.id.clone();
        let name = clean_profile_name(name)?;
        self.ensure_unique_name(&name, Some(&id))?;
        self.profiles[index].name = name;
        self.save_profiles()
    }
    fn delete_profile(&mut self, index: usize) -> Result<(), String> {
        if self.profiles.len() <= 1 { return Err("Нельзя удалить последний профиль. Сначала создайте другой.".into()); }
        let profile = self.profiles.get(index).ok_or("Сначала выберите профиль.")?.clone();
        let root = fs::canonicalize(&self.profiles_root).map_err(|e| format!("Не удалось проверить папку профилей: {e}"))?;
        let path = fs::canonicalize(&profile.path).map_err(|e| format!("Папка профиля недоступна: {e}"))?;
        if !path.starts_with(&root) || path == root {
            return Err("Путь профиля выходит за пределы папки RustV. Удаление отменено.".into());
        }
        fs::remove_dir_all(path).map_err(|e| format!("Не удалось удалить профиль: {e}"))?;
        self.profiles.remove(index);
        if self.settings.last_profile_id == profile.id {
            self.settings.last_profile_id = self.profiles[0].id.clone();
            self.save_settings()?;
        }
        self.save_profiles()
    }
    fn choose(&mut self, index: usize) -> Result<PathBuf, String> {
        let profile = self.profiles.get(index).ok_or("Сначала выберите профиль.")?;
        let path = PathBuf::from(&profile.path);
        if !path.is_dir() { return Err("Папка выбранного профиля не найдена.".into()); }
        self.settings.last_profile_id = profile.id.clone();
        self.save_settings()?;
        Ok(path)
    }
    fn ensure_unique_name(&self, name: &str, except: Option<&str>) -> Result<(), String> {
        if self.profiles.iter().any(|p| Some(p.id.as_str()) != except && p.name.eq_ignore_ascii_case(name)) {
            return Err("Профиль с таким названием уже существует.".into());
        }
        Ok(())
    }
}
fn clean_profile_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() { return Err("Введите название профиля.".into()); }
    if name.chars().count() > 40 { return Err("Название профиля должно быть не длиннее 40 символов.".into()); }
    if name.chars().any(char::is_control) { return Err("Название содержит недопустимые символы.".into()); }
    Ok(name.to_owned())
}

struct ProfileManagerApp {
    store: ProfileStore,
    selected: usize,
    name: String,
    status: String,
    delete_confirm: bool,
    result: Arc<Mutex<Option<PathBuf>>>,
}
impl ProfileManagerApp {
    fn new(store: ProfileStore, result: Arc<Mutex<Option<PathBuf>>>) -> Self {
        let selected = store.profiles.iter().position(|p| p.id == store.settings.last_profile_id).unwrap_or(0);
        let name = store.profiles.get(selected).map(|p| p.name.clone()).unwrap_or_default();
        Self { store, selected, name, status: "Профили хранятся отдельно от Chrome, Edge и Firefox.".into(), delete_confirm: false, result }
    }
    fn selected_name(&self) -> String {
        self.store.profiles.get(self.selected).map(|p| p.name.clone()).unwrap_or_default()
    }
    fn create(&mut self) {
        let name = if self.name.trim().is_empty() { "Новый профиль" } else { self.name.trim() };
        match self.store.create_profile(name) {
            Ok(i) => { self.selected = i; self.name = self.selected_name(); self.status = "Профиль создан.".into(); }
            Err(e) => self.status = e,
        }
        self.delete_confirm = false;
    }
    fn rename(&mut self) {
        match self.store.rename_profile(self.selected, &self.name) {
            Ok(()) => self.status = "Название профиля сохранено.".into(),
            Err(e) => self.status = e,
        }
        self.delete_confirm = false;
    }
    fn delete(&mut self) {
        if !self.delete_confirm {
            self.delete_confirm = true;
            self.status = format!("Нажмите ещё раз, чтобы удалить «{}» вместе со всеми данными.", self.selected_name());
            return;
        }
        match self.store.delete_profile(self.selected) {
            Ok(()) => { self.selected = self.selected.min(self.store.profiles.len().saturating_sub(1)); self.name = self.selected_name(); self.status = "Профиль и его данные удалены.".into(); }
            Err(e) => self.status = e,
        }
        self.delete_confirm = false;
    }
    fn launch(&mut self, ctx: &egui::Context) {
        match self.store.choose(self.selected) {
            Ok(path) => {
                if let Ok(mut result) = self.result.lock() { *result = Some(path); }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.status = e,
        }
    }
}
impl eframe::App for ProfileManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(19,18,29);
        visuals.window_fill = egui::Color32::from_rgb(25,23,38);
        visuals.extreme_bg_color = egui::Color32::from_rgb(13,13,20);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(40,38,58);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(69,58,110);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(103,80,185);
        visuals.selection.bg_fill = egui::Color32::from_rgb(103,80,185);
        ctx.set_visuals(visuals);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("RustV Browser");
            ui.label("Выберите профиль Chromium");
            ui.label(egui::RichText::new("У профилей свои закладки, пароли, история и входы на сайты.")
                .color(egui::Color32::from_rgb(160,157,180)));
            ui.add_space(18.0);
            ui.columns(2, |columns| {
                columns[0].heading("Мои профили");
                egui::ScrollArea::vertical().max_height(280.0).show(&mut columns[0], |ui| {
                    for (index, profile) in self.store.profiles.iter().enumerate() {
                        let label = profile.name.clone();
                        if ui.selectable_label(self.selected == index, label).clicked() {
                            self.selected = index;
                            self.name = self.store.profiles[index].name.clone();
                            self.delete_confirm = false;
                        }
                    }
                });
                columns[1].heading("Управление");
                columns[1].label("Название профиля");
                columns[1].add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
                columns[1].add_space(10.0);
                if columns[1].button("＋  Создать профиль").clicked() { self.create(); }
                if columns[1].button("Переименовать выбранный").clicked() { self.rename(); }
                let label = if self.delete_confirm { "Подтвердить удаление" } else { "Удалить профиль" };
                if columns[1].add_enabled(self.store.profiles.len() > 1,
                    egui::Button::new(egui::RichText::new(label).color(egui::Color32::from_rgb(245,112,125)))).clicked() {
                    self.delete();
                }
            });
            ui.add_space(14.0);
            ui.separator();
            ui.label(egui::RichText::new(&self.status).color(egui::Color32::from_rgb(184,177,211)));
            ui.horizontal(|ui| {
                if ui.add_sized([220.0,38.0], egui::Button::new("Запустить RustV Browser")).clicked() { self.launch(ctx); }
                if ui.add_sized([90.0,38.0], egui::Button::new("Выход")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}
fn open_profile_manager() -> Result<Option<PathBuf>, String> {
    let store = ProfileStore::open()?;
    let result = Arc::new(Mutex::new(None));
    let app_result = Arc::clone(&result);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([760.0,510.0]).with_resizable(false),
        ..Default::default()
    };
    eframe::run_native("RustV Browser", options, Box::new(move |_cc| {
        Ok(Box::new(ProfileManagerApp::new(store, app_result)))
    })).map_err(|e| format!("Не удалось открыть окно RustV: {e}"))?;
    let selected = result.lock().map_err(|_| "Не удалось получить выбранный профиль.")?.clone();
    Ok(selected)
}

fn wide_null(value: &str) -> Vec<u16> { value.encode_utf16().chain(std::iter::once(0)).collect() }
fn show_error(message: &str) {
    let text = wide_null(message);
    let title = wide_null("RustV Browser");
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10); }
}
fn process_tree_ids(root_pid: u32) -> Vec<u32> {
    let mut entries = Vec::<(u32,u32,bool)>::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);
        if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE { return Vec::new(); }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snapshot,&mut entry) != 0 {
            loop {
                let end = entry.exe_file.iter().position(|&unit| unit == 0).unwrap_or(MAX_PATH);
                let name = String::from_utf16_lossy(&entry.exe_file[..end]);
                entries.push((entry.process_id,entry.parent_process_id,name.eq_ignore_ascii_case("chrome.exe")));
                if Process32NextW(snapshot,&mut entry) == 0 { break; }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    let mut tree = HashSet::new();
    tree.insert(root_pid);
    loop {
        let old = tree.len();
        for (pid,parent,is_chromium) in &entries {
            if *is_chromium && tree.contains(parent) { tree.insert(*pid); }
        }
        if tree.len() == old { break; }
    }
    entries.into_iter().filter_map(|(pid,_,is_chromium)|
        if is_chromium && tree.contains(&pid) { Some(pid) } else { None }
    ).collect()
}
unsafe extern "system" fn collect_visible_window(window: Hwnd, parameter: LParam) -> Bool {
    if IsWindowVisible(window) == 0 { return 1; }
    let ids = &mut *(parameter as *mut Vec<u32>);
    let mut pid = 0u32;
    if GetWindowThreadProcessId(window,&mut pid) != 0 && pid != 0 { ids.push(pid); }
    1
}
fn visible_window_process_ids() -> HashSet<u32> {
    let mut ids = Vec::new();
    unsafe { let _ = EnumWindows(Some(collect_visible_window),&mut ids as *mut Vec<u32> as LParam); }
    ids.into_iter().collect()
}
fn foreground_process_id() -> Option<u32> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() { return None; }
        let mut pid = 0u32;
        if GetWindowThreadProcessId(window,&mut pid) == 0 || pid == 0 { None } else { Some(pid) }
    }
}
fn set_process_mode(pid: u32, background: bool) -> bool {
    unsafe {
        let process = OpenProcess(PROCESS_SET_INFORMATION,0,pid);
        if process.is_null() { return false; }
        let cpu = if background { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
        let memory = ProcessMemoryPriorityInformation { memory_priority: if background { MEMORY_PRIORITY_VERY_LOW } else { MEMORY_PRIORITY_NORMAL } };
        let cpu_ok = SetPriorityClass(process,cpu) != 0;
        let memory_ok = SetProcessInformation(process,PROCESS_MEMORY_PRIORITY_CLASS,
            &memory as *const ProcessMemoryPriorityInformation as *const c_void,
            std::mem::size_of::<ProcessMemoryPriorityInformation>() as u32) != 0;
        let _ = CloseHandle(process);
        cpu_ok || memory_ok
    }
}
fn update_process_modes(pids: &[u32], background: bool, applied: &mut HashMap<u32,bool>) {
    let current: HashSet<u32> = pids.iter().copied().collect();
    applied.retain(|pid,_| current.contains(pid));
    for &pid in pids {
        if applied.get(&pid).copied() == Some(background) { continue; }
        if set_process_mode(pid,background) { applied.insert(pid,background); }
    }
}
fn supervise_chromium(mut child: Child) -> std::io::Result<()> {
    let root_pid = child.id();
    let mut applied = HashMap::<u32,bool>::new();
    let mut saw_window = false;
    let mut child_finished = false;
    let mut no_process_since: Option<Instant> = None;
    loop {
        let pids = process_tree_ids(root_pid);
        let visible = visible_window_process_ids();
        if pids.iter().any(|pid| visible.contains(pid)) { saw_window = true; }
        let foreground = foreground_process_id().map(|pid| pids.contains(&pid)).unwrap_or(false);
        let background = saw_window && !pids.is_empty() && !foreground;
        update_process_modes(&pids,background,&mut applied);
        if !child_finished { child_finished = child.try_wait()?.is_some(); }
        if pids.is_empty() && child_finished {
            let since = no_process_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(3) { break; }
        } else { no_process_since = None; }
        thread::sleep(Duration::from_millis(1400));
    }
    Ok(())
}

fn run() -> Result<(),String> {
    let exe = env::current_exe().map_err(|e| format!("Не удалось определить путь RustV: {e}"))?;
    let install_dir = exe.parent().ok_or("Не удалось определить папку RustV.")?;
    let chromium_exe = install_dir.join("Chromium").join("chrome.exe");
    let memory_saver = install_dir.join("_RustV").join("MemorySaver");
    if !chromium_exe.is_file() {
        return Err(format!("Не найден Chromium:
{}

Переустановите RustV Browser.",chromium_exe.display()));
    }
    let Some(profile) = open_profile_manager()? else { return Ok(()); };
    let mut command = Command::new(&chromium_exe);
    command.arg(format!("--user-data-dir={}",profile.display()))
        .arg("--no-first-run").arg("--no-default-browser-check");
    if memory_saver.join("manifest.json").is_file() {
        command.arg(format!("--load-extension={}",memory_saver.display()));
    }
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() { command.arg("https://duckduckgo.com"); } else { command.args(args); }
    let child = command.spawn().map_err(|e| format!("Не удалось запустить Chromium: {e}"))?;
    supervise_chromium(child).map_err(|e| format!("Ошибка RustV Core: {e}"))?;
    Ok(())
}
fn main() { if let Err(error) = run() { show_error(&error); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_names_are_trimmed_and_validated() {
        assert_eq!(clean_profile_name(" Учёба ").unwrap(),"Учёба");
        assert!(clean_profile_name(" ").is_err());
        assert!(clean_profile_name(&"x".repeat(41)).is_err());
    }
    #[test]
    fn background_priority_is_lower_than_foreground() {
        assert_ne!(BELOW_NORMAL_PRIORITY_CLASS,NORMAL_PRIORITY_CLASS);
        assert!(MEMORY_PRIORITY_VERY_LOW < MEMORY_PRIORITY_NORMAL);
    }
}