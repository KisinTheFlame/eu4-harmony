//! Native Windows message box prompts shown by `version.dll` when Harmony's
//! core DLL cannot be found or fails to load.
//!
//! Kept self-contained and cold-path only: `user32.dll` is loaded dynamically
//! from System32 only when a prompt is actually shown, so normal startups and
//! non-EU4 processes that load `version.dll` never pull `user32.dll` into the
//! proxy's static import table.
use eu4_harmony_loc::Language;
use std::{ffi::c_void, path::Path};
use windows_sys::Win32::{
    Foundation::FreeLibrary,
    Globalization::GetUserDefaultUILanguage,
    System::{
        LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH},
        SystemInformation::GetSystemDirectoryW,
    },
};

const MB_OK: u32 = 0x0000_0000;
const MB_ICONWARNING: u32 = 0x0000_0030;
const MB_SETFOREGROUND: u32 = 0x0001_0000;
const MB_TOPMOST: u32 = 0x0004_0000;

/// Why the proxy could not hand startup off to `eu4_harmony_core.dll`.
pub(crate) enum CoreProblem<'a> {
    /// No `eu4_harmony_core.dll` was found beside `version.dll` or in
    /// Harmony's official Steam Workshop folders.
    Missing,
    /// `LoadLibraryExW` failed on the core DLL at `path`.
    LoadFailed { path: &'a Path, error: u32 },
    /// The DLL at `path` loaded, but did not export `eu4_harmony_bootstrap`.
    MissingBootstrap { path: &'a Path },
}

/// Whether this launch is unattended (`-harmony_hidden` or `-harmony_test_game`)
/// and must never block on a dialog.
pub(crate) fn is_unattended(command_line: &str) -> bool {
    let hidden = eu4_harmony_folders::command_words(command_line).iter().any(|word| eu4_harmony_folders::same_switch(word, "-harmony_hidden"));
    hidden || eu4_harmony_folders::switch_value(command_line, "-harmony_test_game").is_some()
}

/// Shows a localized warning dialog for `problem` unless the launch is
/// unattended. When called from the `DllMain` fallback while the Windows
/// loader lock is still held, defers the dialog to a helper thread so
/// `LoadLibraryExW`/`MessageBoxW` never run under the loader lock.
pub(crate) fn tell(game_dir: &Path, command_line: &str, problem: CoreProblem<'_>, under_loader_lock: bool) {
    if is_unattended(command_line) {
        return;
    }
    let language = player_language(game_dir, command_line);
    let text = format_message(language, &problem);
    if under_loader_lock {
        let _ = std::thread::spawn(move || show_message_box(&text));
    } else {
        show_message_box(&text);
    }
}

fn player_language(game_dir: &Path, command_line: &str) -> Language {
    if let Ok(user_dir) = eu4_harmony_folders::user_dir_of(command_line, Some(game_dir)) {
        if let Ok(settings) = std::fs::read_to_string(user_dir.join(eu4_harmony_folders::HARMONY).join("settings.txt")) {
            if let Some(language) = language_from_settings(&settings) {
                return language;
            }
        }
    }
    let id = unsafe { GetUserDefaultUILanguage() };
    Language::from_windows(id).unwrap_or(Language::English)
}

/// Reads `language="simp_chinese"` (or `l_simp_chinese`) from Harmony's
/// `eu4-harmony/settings.txt` without pulling in `eu4-harmony-manifest`.
fn language_from_settings(text: &str) -> Option<Language> {
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() != "language" {
            continue;
        }
        let value = value.trim();
        let unquoted = value.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(value).trim();
        let id = unquoted.strip_prefix("l_").unwrap_or(unquoted);
        if let Some(language) = Language::from_id(id) {
            return Some(language);
        }
    }
    None
}

fn format_message(language: Language, problem: &CoreProblem<'_>) -> String {
    match problem {
        CoreProblem::Missing => missing_message(language).to_string(),
        CoreProblem::LoadFailed { path, error } => load_failed_message(language, &path.display().to_string(), *error),
        CoreProblem::MissingBootstrap { path } => missing_bootstrap_message(language, &path.display().to_string()),
    }
}

fn missing_message(language: Language) -> &'static str {
    match language {
        Language::SimpChinese => {
            "Harmony 没能启动，游戏将以原版运行（基于 Harmony 的 Mod 不会生效）：找不到核心文件 eu4-harmony\\eu4_harmony_core.dll。\n\n\
             • Steam 创意工坊安装：请确认已订阅 Harmony 并等待 Steam 下载完成。\n\
             • 手动压缩包安装：请将压缩包里的 eu4-harmony 文件夹与 version.dll 一起放到游戏目录（eu4.exe 旁）。\n\
             • 也请检查杀毒软件是否误删或隔离了核心文件。\n\n\
             如果你不再使用 Harmony（或需要联机），请从游戏目录删除或移走 version.dll。"
        }
        Language::TradChinese => {
            "Harmony 無法啟動，遊戲將以原版執行（基於 Harmony 的模組不會生效）：找不到核心檔案 eu4-harmony\\eu4_harmony_core.dll。\n\n\
             • Steam 工作坊安裝：請確認已訂閱 Harmony 並等待 Steam 下載完成。\n\
             • 手動壓縮檔安裝：請將壓縮檔中的 eu4-harmony 資料夾連同 version.dll 一起放到遊戲資料夾（eu4.exe 旁）。\n\
             • 也請檢查防毒軟體是否誤刪或隔離了核心檔案。\n\n\
             如果你不再使用 Harmony（或需要多人連線），請從遊戲資料夾刪除或移走 version.dll。"
        }
        Language::Japanese => {
            "Harmony を起動できなかったため、ゲームは通常版として起動します（Harmony 対応 Mod は有効になりません）：コアファイル eu4-harmony\\eu4_harmony_core.dll が見つかりません。\n\n\
             • Steam ワークショップから導入した場合：Harmony をサブスクライブし、Steam のダウンロードが完了しているか確認してください。\n\
             • 手動アーカイブから導入した場合：eu4-harmony フォルダも version.dll と一緒にゲームフォルダ（eu4.exe の隣）へ配置してください。\n\
             • セキュリティソフトがコアファイルを削除・隔離していないかも確認してください。\n\n\
             Harmony を使用しない場合（またはマルチプレイ時）は、ゲームフォルダから version.dll を削除するか移動してください。"
        }
        Language::Korean => {
            "Harmony를 시작하지 못해 게임이 기본 상태로 실행됩니다(Harmony 기반 모드는 적용되지 않습니다): 핵심 파일 eu4-harmony\\eu4_harmony_core.dll을 찾을 수 없습니다.\n\n\
             • Steam 창작마당 설치: Harmony를 구독 중이며 Steam 다운로드가 완료되었는지 확인해 주세요.\n\
             • 수동 압축 파일 설치: 압축 파일의 eu4-harmony 폴더도 version.dll과 함께 게임 폴더(eu4.exe 옆)에 넣어 주세요.\n\
             • 백신 프로그램이 핵심 파일을 삭제하거나 격리하지 않았는지도 확인해 주세요.\n\n\
             Harmony를 더 이상 사용하지 않거나 멀티플레이를 하려면 게임 폴더에서 version.dll을 삭제하거나 옮겨 주세요."
        }
        Language::French => {
            "Harmony n'a pas pu démarrer, le jeu va donc se lancer sans modification (les mods basés sur Harmony seront inactifs) : le fichier eu4-harmony\\eu4_harmony_core.dll est introuvable.\n\n\
             • Installation via le Steam Workshop : vérifiez que vous êtes abonné à Harmony et que Steam a terminé le téléchargement.\n\
             • Installation manuelle par archive : placez également le dossier eu4-harmony dans le dossier du jeu à côté de eu4.exe et version.dll.\n\
             • Vérifiez aussi que votre antivirus n'a pas supprimé ou mis en quarantaine ce fichier.\n\n\
             Si vous ne souhaitez plus utiliser Harmony (ou pour jouer en multijoueur), supprimez ou déplacez version.dll hors du dossier du jeu."
        }
        Language::German => {
            "Harmony konnte nicht starten, daher läuft das Spiel unverändert (Mods, die auf Harmony aufbauen, sind inaktiv): Die Datei eu4-harmony\\eu4_harmony_core.dll wurde nicht gefunden.\n\n\
             • Steam-Workshop-Installation: Stellen Sie sicher, dass Harmony abonniert ist und Steam den Download abgeschlossen hat.\n\
             • Manuelle Archiv-Installation: Kopieren Sie auch den Ordner eu4-harmony zusammen mit version.dll in den Spielordner neben eu4.exe.\n\
             • Prüfen Sie außerdem, ob eine Antivirensoftware die Datei entfernt oder in Quarantäne verschoben hat.\n\n\
             Wenn Sie Harmony nicht mehr verwenden möchten (oder im Mehrspielermodus spielen wollen), löschen oder verschieben Sie version.dll aus dem Spielordner."
        }
        Language::Spanish => {
            "Harmony no pudo iniciarse, por lo que el juego se ejecutará sin cambios (los mods que dependen de Harmony permanecerán inactivos): no se encontró eu4-harmony\\eu4_harmony_core.dll.\n\n\
             • Instalación desde Steam Workshop: asegúrate de estar suscrito a Harmony y de que Steam haya terminado de descargarlo.\n\
             • Instalación manual desde archivo comprimido: extrae también la carpeta eu4-harmony en la carpeta del juego junto a eu4.exe y version.dll.\n\
             • Comprueba además si tu antivirus eliminó o puso en cuarentena el archivo.\n\n\
             Si ya no quieres usar Harmony (o vas a jugar en multijugador), elimina o mueve version.dll fuera de la carpeta del juego."
        }
        _ => {
            "Harmony could not start, so the game will run unmodified (mods built on Harmony will be inactive): could not find eu4-harmony\\eu4_harmony_core.dll.\n\n\
             • Steam Workshop install: make sure you are subscribed to Harmony and Steam has finished downloading it.\n\
             • Manual archive install: place the eu4-harmony folder into the game folder next to eu4.exe alongside version.dll.\n\
             • Also check whether antivirus software removed or quarantined the core DLL.\n\n\
             If you no longer want to use Harmony (or want to play multiplayer), delete or move version.dll out of the game folder."
        }
    }
}

fn load_failed_message(language: Language, path: &str, error: u32) -> String {
    match language {
        Language::SimpChinese => format!(
            "Harmony 没能启动，游戏将以原版运行（基于 Harmony 的 Mod 不会生效）：无法加载核心文件（Windows 错误码 {error}）。\n\n\
             文件位置：{path}\n\n\
             这通常是因为杀毒软件拦截了该文件，或文件下载不完整。请将该文件加入杀毒软件排除项、重新下载 Harmony，或查看游戏文档目录下的 eu4-harmony\\logs\\proxy.log。"
        ),
        Language::TradChinese => format!(
            "Harmony 無法啟動，遊戲將以原版執行（基於 Harmony 的模組不會生效）：無法載入核心檔案（Windows 錯誤碼 {error}）。\n\n\
             檔案位置：{path}\n\n\
             這通常是防毒軟體攔截了該檔案，或檔案下載不完整所致。請將其加入防毒排除項目、重新下載 Harmony，或查看遊戲文件資料夾下的 eu4-harmony\\logs\\proxy.log。"
        ),
        Language::Japanese => format!(
            "Harmony を起動できなかったため、ゲームは通常版として起動します（Harmony 対応 Mod は有効になりません）：コアファイルを読み込めませんでした（Windows エラー {error}）。\n\n\
             パス：{path}\n\n\
             セキュリティソフトによるブロックやダウンロード破損が原因の場合があります。除外設定に追加するか Harmony を再ダウンロードし、必要に応じてドキュメントフォルダ内の eu4-harmony\\logs\\proxy.log を確認してください。"
        ),
        Language::Korean => format!(
            "Harmony를 시작하지 못해 게임이 기본 상태로 실행됩니다(Harmony 기반 모드는 적용되지 않습니다): 핵심 파일을 불러오지 못했습니다(Windows 오류 {error}).\n\n\
             경로: {path}\n\n\
             백신 프로그램의 차단이나 불완전한 다운로드가 원인일 수 있습니다. 백신 예외에 추가하거나 Harmony를 다시 다운로드하고, 필요하면 문서 폴더의 eu4-harmony\\logs\\proxy.log를 확인해 주세요."
        ),
        Language::French => format!(
            "Harmony n'a pas pu démarrer, le jeu va donc se lancer sans modification (les mods basés sur Harmony seront inactifs) : impossible de charger le fichier principal (erreur Windows {error}).\n\n\
             Chemin : {path}\n\n\
             Cela provient généralement d'un blocage par l'antivirus ou d'un téléchargement incomplet. Ajoutez le fichier aux exclusions de votre antivirus, retéléchargez Harmony ou consultez eu4-harmony\\logs\\proxy.log dans le dossier Documents du jeu."
        ),
        Language::German => format!(
            "Harmony konnte nicht starten, daher läuft das Spiel unverändert (Mods, die auf Harmony aufbauen, sind inaktiv): Die Kerndatei konnte nicht geladen werden (Windows-Fehler {error}).\n\n\
             Pfad: {path}\n\n\
             Dies wird meist durch eine Antivirensoftware oder einen unvollständigen Download verursacht. Fügen Sie die Datei zu den Ausnahmen hinzu, laden Sie Harmony erneut herunter oder prüfen Sie eu4-harmony\\logs\\proxy.log im Dokumente-Ordner des Spiels."
        ),
        Language::Spanish => format!(
            "Harmony no pudo iniciarse, por lo que el juego se ejecutará sin cambios (los mods que dependen de Harmony permanecerán inactivos): no se pudo cargar el archivo principal (error de Windows {error}).\n\n\
             Ruta: {path}\n\n\
             Esto suele deberse a un bloqueo del antivirus o a una descarga incompleta. Añade el archivo a las exclusiones del antivirus, vuelve a descargar Harmony o revisa eu4-harmony\\logs\\proxy.log en la carpeta Documentos del juego."
        ),
        _ => format!(
            "Harmony could not start, so the game will run unmodified (mods built on Harmony will be inactive): failed to load the core DLL (Windows error {error}).\n\n\
             Path: {path}\n\n\
             This is usually caused by antivirus software blocking the file or an incomplete download. Add it to your antivirus exclusions, redownload Harmony, or check eu4-harmony\\logs\\proxy.log in the game's documents folder."
        ),
    }
}

fn missing_bootstrap_message(language: Language, path: &str) -> String {
    match language {
        Language::SimpChinese => format!(
            "Harmony 没能启动，游戏将以原版运行（基于 Harmony 的 Mod 不会生效）：核心文件已损坏或与当前 version.dll 不匹配（缺少 eu4_harmony_bootstrap 导出）。\n\n\
             文件位置：{path}\n\n\
             请重新下载 Harmony，并确认游戏目录中的 version.dll 与核心文件来自同一版本。"
        ),
        Language::TradChinese => format!(
            "Harmony 無法啟動，遊戲將以原版執行（基於 Harmony 的模組不會生效）：核心檔案已損毀或與目前的 version.dll 不相符（缺少 eu4_harmony_bootstrap 匯出）。\n\n\
             檔案位置：{path}\n\n\
             請重新下載 Harmony，並確認遊戲資料夾中的 version.dll 與核心檔案來自相同版本。"
        ),
        Language::Japanese => format!(
            "Harmony を起動できなかったため、ゲームは通常版として起動します（Harmony 対応 Mod は有効になりません）：コアファイルが破損しているか、現在の version.dll と一致しません（eu4_harmony_bootstrap が見つかりません）。\n\n\
             パス：{path}\n\n\
             Harmony を再ダウンロードし、ゲームフォルダの version.dll と同じバージョンであることを確認してください。"
        ),
        Language::Korean => format!(
            "Harmony를 시작하지 못해 게임이 기본 상태로 실행됩니다(Harmony 기반 모드는 적용되지 않습니다): 핵심 파일이 손상되었거나 현재 version.dll과 일치하지 않습니다(eu4_harmony_bootstrap 내보내기 누락).\n\n\
             경로: {path}\n\n\
             Harmony를 다시 다운로드하고 게임 폴더의 version.dll과 핵심 파일이 같은 버전인지 확인해 주세요."
        ),
        Language::French => format!(
            "Harmony n'a pas pu démarrer, le jeu va donc se lancer sans modification (les mods basés sur Harmony seront inactifs) : le fichier principal est corrompu ou incompatible avec version.dll (export eu4_harmony_bootstrap manquant).\n\n\
             Chemin : {path}\n\n\
             Retéléchargez Harmony et vérifiez que version.dll dans le dossier du jeu provient de la même version."
        ),
        Language::German => format!(
            "Harmony konnte nicht starten, daher läuft das Spiel unverändert (Mods, die auf Harmony aufbauen, sind inaktiv): Die Kerndatei ist beschädigt oder passt nicht zu version.dll (Export eu4_harmony_bootstrap fehlt).\n\n\
             Pfad: {path}\n\n\
             Laden Sie Harmony erneut herunter und stellen Sie sicher, dass version.dll im Spielordner aus derselben Version stammt."
        ),
        Language::Spanish => format!(
            "Harmony no pudo iniciarse, por lo que el juego se ejecutará sin cambios (los mods que dependen de Harmony permanecerán inactivos): el archivo principal está dañado o no coincide con version.dll (falta la exportación eu4_harmony_bootstrap).\n\n\
             Ruta: {path}\n\n\
             Vuelve a descargar Harmony y comprueba que version.dll en la carpeta del juego corresponda a la misma versión."
        ),
        _ => format!(
            "Harmony could not start, so the game will run unmodified (mods built on Harmony will be inactive): the core DLL is corrupted or does not match version.dll (missing eu4_harmony_bootstrap export).\n\n\
             Path: {path}\n\n\
             Redownload Harmony and make sure version.dll in the game folder comes from the same release."
        ),
    }
}

fn system_user32() -> Vec<u16> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let mut path = buf[..n.min(buf.len())].to_vec();
    path.extend("\\user32.dll".encode_utf16());
    path.push(0);
    path
}

fn show_message_box(text: &str) {
    let path = system_user32();
    let user32 = unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if user32.is_null() {
        return;
    }
    if let Some(proc) = unsafe { GetProcAddress(user32, c"MessageBoxW".as_ptr() as *const u8) } {
        let message_box: unsafe extern "system" fn(*mut c_void, *const u16, *const u16, u32) -> i32 = unsafe { std::mem::transmute(proc) };
        let text_w: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let title_w: Vec<u16> = "Harmony\0".encode_utf16().collect();
        unsafe { message_box(std::ptr::null_mut(), text_w.as_ptr(), title_w.as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST) };
    }
    unsafe { FreeLibrary(user32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unattended_switches_suppress_dialogs() {
        assert!(!is_unattended("eu4.exe"));
        assert!(!is_unattended("eu4.exe -skiplauncher -harmony_remote"));
        assert!(is_unattended("eu4.exe -harmony_hidden"));
        assert!(is_unattended("eu4.exe --HARMONY_HIDDEN"));
        assert!(is_unattended("eu4.exe -harmony_test_game=qa"));
        assert!(is_unattended(r#"eu4.exe --harmony_test_game="smoke""#));
    }

    #[test]
    fn parses_language_from_harmony_settings() {
        assert_eq!(language_from_settings("\u{feff}language=\"simp_chinese\" # note\n"), Some(Language::SimpChinese));
        assert_eq!(language_from_settings("map_outline=yes\nlanguage=japanese\n"), Some(Language::Japanese));
        assert_eq!(language_from_settings("language=\"l_german\"\n"), Some(Language::German));
        assert_eq!(language_from_settings("# language=\"french\"\nlanguage=\"unknown\"\n"), None);
    }

    #[test]
    fn localized_prompts_cover_all_eight_framework_languages_and_chinese_quote_rules() {
        let path = Path::new(r"D:\SteamLibrary\steamapps\workshop\content\236850\3850559443\eu4-harmony\eu4_harmony_core.dll");
        let languages = [
            Language::English,
            Language::SimpChinese,
            Language::TradChinese,
            Language::Japanese,
            Language::Korean,
            Language::French,
            Language::German,
            Language::Spanish,
        ];
        for lang in languages {
            let missing = format_message(lang, &CoreProblem::Missing);
            let failed = format_message(lang, &CoreProblem::LoadFailed { path, error: 126 });
            let invalid = format_message(lang, &CoreProblem::MissingBootstrap { path });
            assert!(missing.contains("eu4_harmony_core.dll"), "{lang:?}: {missing}");
            assert!(missing.contains("version.dll"), "{lang:?}: {missing}");
            assert!(failed.contains("126") && failed.contains("eu4_harmony_core.dll"), "{lang:?}: {failed}");
            assert!(invalid.contains("eu4_harmony_bootstrap") && invalid.contains("eu4_harmony_core.dll"), "{lang:?}: {invalid}");
            if matches!(lang, Language::SimpChinese | Language::TradChinese) {
                for text in [&missing, &failed, &invalid] {
                    assert!(!text.contains(['"', '\'', '“', '”', '‘', '’']), "forbidden quote in {lang:?}: {text}");
                }
            }
        }
        // Unlisted languages fall back to English.
        assert_eq!(format_message(Language::Russian, &CoreProblem::Missing), format_message(Language::English, &CoreProblem::Missing));
    }
}
