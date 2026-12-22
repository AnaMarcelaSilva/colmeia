//! Abrir a pasta da tarefa fora da Colmeia: no editor (IntelliJ ou VS Code) ou
//! no gerenciador de arquivos; e um vídeo anexado, no reprodutor do sistema.
//! Os programas são chamados direto, sem shell, e a pasta (ou o arquivo) vai
//! como um argumento só.

use std::path::Path;
use std::process::{Command, Stdio};

/// Um comando sem as variáveis da Colmeia (COLMEIA_DIR, COLMEIA_DADOS,
/// COLMEIA_NUCLEO…): o programa aberto não precisa saber onde ficam o
/// núcleo e os dados.
fn comando_limpo(programa: &str) -> Command {
    let mut comando = Command::new(no_windows(programa));
    for (nome, _) in std::env::vars_os() {
        if nome.to_str().is_some_and(|n| n.starts_with("COLMEIA_")) {
            comando.env_remove(&nome);
        }
    }
    comando
}

/// Editores procurados no PATH, na ordem: nome para mostrar e comando.
const EDITORES: [(&str, &str); 2] = [("IntelliJ", "idea"), ("VS Code", "code")];

/// O primeiro editor instalado, se houver. `COLMEIA_EDITOR=comando` escolhe outro.
pub fn editor() -> Option<(&'static str, &'static str)> {
    if let Ok(comando) = std::env::var("COLMEIA_EDITOR")
        && !comando.is_empty()
    {
        return Some(("editor", Box::leak(comando.into_boxed_str())));
    }
    EDITORES.into_iter().find(|(_, comando)| no_path(comando))
}

/// No Windows, o `code` do VS Code é um `code.cmd`: o Command do Rust só
/// acha um .exe sozinho, então o .cmd vai pelo caminho completo (o Rust
/// escapa os argumentos de um .cmd).
fn no_windows(programa: &str) -> std::ffi::OsString {
    if cfg!(windows)
        && Path::new(programa).extension().is_none()
        && let Some(caminhos) = std::env::var_os("PATH")
    {
        for dir in std::env::split_paths(&caminhos) {
            if dir.join(format!("{programa}.exe")).is_file() {
                break;
            }
            let cmd = dir.join(format!("{programa}.cmd"));
            if cmd.is_file() {
                return cmd.into_os_string();
            }
        }
    }
    programa.into()
}

fn no_path(comando: &str) -> bool {
    let Some(caminhos) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&caminhos).any(|dir| {
        let caminho = dir.join(comando);
        caminho.is_file() || (cfg!(windows) && dir.join(format!("{comando}.cmd")).is_file())
    })
}

/// Abre `pasta` com o programa, sem esperar ele terminar.
pub fn abrir_com(programa: &str, pasta: &str) -> Result<(), String> {
    if !Path::new(pasta).is_dir() {
        return Err(format!("a pasta {pasta} não existe"));
    }
    let mut comando = comando_limpo(programa);
    comando.arg(pasta).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Em grupo próprio: fechar a Colmeia não fecha o editor.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut comando, 0);
    let mut filho = comando.spawn().map_err(|e| e.to_string())?;
    // Recolhe o processo quando ele terminar, para não sobrar processo zumbi.
    std::thread::spawn(move || filho.wait());
    Ok(())
}

/// Abre um arquivo da pasta da tarefa no editor, sem esperar.
pub fn abrir_arquivo_com(programa: &str, arquivo: &str) -> Result<(), String> {
    if !Path::new(arquivo).is_file() {
        return Err("o arquivo não está mais lá".into());
    }
    let mut comando = comando_limpo(programa);
    comando.arg(arquivo).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut comando, 0);
    let mut filho = comando.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || filho.wait());
    Ok(())
}

/// Os argumentos para abrir o arquivo numa linha: o IntelliJ usa
/// `--line N arquivo`, o VS Code `--goto arquivo:N`; outro editor recebe só o arquivo.
fn argumentos_na_linha(programa: &str, arquivo: &str, linha: Option<usize>) -> Vec<String> {
    let nome = Path::new(programa).file_stem().and_then(|n| n.to_str()).unwrap_or(programa);
    match (nome, linha) {
        ("idea" | "idea.sh" | "idea64", Some(n)) => vec!["--line".into(), n.to_string(), arquivo.into()],
        ("code", Some(n)) => vec!["--goto".into(), format!("{arquivo}:{n}")],
        _ => vec![arquivo.into()],
    }
}

/// Abre o arquivo no editor, na linha (se houver).
pub fn abrir_na_linha(programa: &str, arquivo: &str, linha: Option<usize>) -> Result<(), String> {
    if !Path::new(arquivo).is_file() {
        return Err("o arquivo não está mais lá".into());
    }
    let mut comando = comando_limpo(programa);
    comando.args(argumentos_na_linha(programa, arquivo, linha)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut comando, 0);
    let mut filho = comando.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || filho.wait());
    Ok(())
}

/// Extensões que o "Abrir no sistema" aceita: documentos, imagens e mídia.
/// Fora da lista (scripts, .desktop, executáveis, arquivos sem extensão)
/// só abre no editor: o abridor do sistema poderia executar.
const EXTENSOES_DO_SISTEMA: [&str; 24] = [
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "txt", "md", "csv", "json", "xml", "log", "odt", "ods", "odp", "docx", "xlsx", "pptx", "mp4",
    "webm", "mkv", "mov",
];

/// Diz se o arquivo pode ir para o abridor do sistema (pela extensão, de uma lista fixa).
pub fn abre_no_sistema(nome: &str) -> bool {
    let Some((base, extensao)) = nome.rsplit_once('.') else { return false };
    !base.is_empty() && EXTENSOES_DO_SISTEMA.contains(&extensao.to_ascii_lowercase().as_str())
}

/// Abre um arquivo da pasta da tarefa com o aplicativo padrão (só os da lista).
pub fn abrir_no_sistema(arquivo: &str) -> Result<(), String> {
    let nome = Path::new(arquivo).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if !abre_no_sistema(nome) {
        return Err("este tipo de arquivo só abre no editor".into());
    }
    abrir_arquivo_com(abridor(), arquivo)
}

/// Abre no navegador uma página publicada por um agente. Só aceita o
/// .html que o próprio app gravou na pasta `colmeia-paginas` do usuário;
/// qualquer outro .html continua indo só para o editor.
pub fn abrir_pagina_gravada(arquivo: &str) -> Result<(), String> {
    let caminho = Path::new(arquivo);
    let da_colmeia = caminho.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "colmeia-paginas");
    let html = caminho.extension().is_some_and(|e| e == "html");
    if !da_colmeia || !html {
        return Err("só abro páginas gravadas pela Colmeia".into());
    }
    abrir_arquivo_com(abridor(), arquivo)
}

pub fn abrir_pasta(pasta: &str) -> Result<(), String> {
    abrir_com(abridor(), pasta)
}

/// Abre um endereço https no navegador padrão (a página de uma versão).
pub fn abrir_link(endereco: &str) -> Result<(), String> {
    if !endereco.starts_with("https://") {
        return Err("o endereço precisa ser https".into());
    }
    let mut comando = comando_limpo(abridor());
    comando.arg(endereco).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut comando, 0);
    let mut filho = comando.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || filho.wait());
    Ok(())
}

/// Programa que abre um arquivo com o aplicativo padrão do sistema.
fn abridor() -> &'static str {
    if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// Abre um arquivo (um vídeo anexado) com o aplicativo padrão, sem esperar.
/// O caminho vem do núcleo, montado pelo hash e com extensão de vídeo.
/// `ao_falhar` é chamado (numa thread) se o abridor terminar com erro, o que
/// quer dizer que não há programa para o tipo do arquivo.
pub fn abrir_arquivo(arquivo: &str, ao_falhar: impl FnOnce(String) + Send + 'static) -> Result<(), String> {
    if !Path::new(arquivo).is_file() {
        return Err("o arquivo não está mais lá".into());
    }
    let mut comando = comando_limpo(abridor());
    comando.arg(arquivo).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut comando, 0);
    let mut filho = comando.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => SEM_REPRODUTOR.to_string(),
        _ => e.to_string(),
    })?;
    // Recolhe o processo; um código de erro do xdg-open quer dizer que ele
    // não achou um programa para o tipo do arquivo.
    // O explorer do Windows sai com código 1 mesmo quando abre: lá o código não diz nada.
    std::thread::spawn(move || {
        if filho.wait().is_ok_and(|s| !s.success()) && !cfg!(windows) {
            ao_falhar(SEM_REPRODUTOR.to_string());
        }
    });
    Ok(())
}

/// Abre o programa da abelha fixa do perfil, solto da janela (fechar a
/// Colmeia não leva a abelha). Se ela já está aberta, a nova sai sozinha.
/// COLMEIA_ABELHA aponta outro executável (para testar).
pub fn abrir_abelha_fixa(perfil: i64) -> Result<(), String> {
    let caminho = canal::executavel("colmeia-abelha", "COLMEIA_ABELHA").ok_or("não encontrei o programa colmeia-abelha ao lado da Colmeia")?;
    let mut comando = Command::new(&caminho);
    comando.arg("--perfil").arg(perfil.to_string());
    canal::iniciar_solto(comando).map_err(|e| canal::erro_ao_iniciar(&e))
}

/// O dia de hoje no fuso do computador, "2026-10-16": o mesmo formato do
/// `data` que o núcleo manda no fim do agente (o Concluído mostra só o de hoje).
pub fn hoje() -> String {
    let (ano, mes, dia, ..) = agora_local();
    format!("{ano:04}-{mes:02}-{dia:02}")
}

/// A hora de agora no fuso do computador, "14:41".
pub fn hora_local() -> String {
    let (.., hora, minuto) = agora_local();
    format!("{hora:02}:{minuto:02}")
}

#[cfg(unix)]
fn agora_local() -> (i32, u32, u32, u32, u32) {
    // SAFETY: localtime_r só escreve no `tm` que recebe; time(NULL) não lê nada.
    unsafe {
        let agora = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&agora, &mut tm).is_null() {
            return (1970, 1, 1, 0, 0);
        }
        (tm.tm_year + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32)
    }
}

#[cfg(windows)]
fn agora_local() -> (i32, u32, u32, u32, u32) {
    // SAFETY: GetLocalTime só preenche o SYSTEMTIME que recebe.
    let st = unsafe {
        let mut st: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        st
    };
    (st.wYear as i32, st.wMonth as u32, st.wDay as u32, st.wHour as u32, st.wMinute as u32)
}

pub const SEM_REPRODUTOR: &str = "Não achei um reprodutor de vídeo. Instale um, por exemplo mpv ou VLC.";

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_documentos_e_imagens_vao_para_o_abridor_do_sistema() {
        for nome in ["relatorio.PDF", "tela.png", "README.md", "dados.csv"] {
            assert!(abre_no_sistema(nome), "{nome}");
        }
        for nome in ["instalar.sh", "atalho.desktop", "programa", "Makefile", ".env", "app.exe", "script.py", "pagina.html", ".png"] {
            assert!(!abre_no_sistema(nome), "{nome}");
        }
    }

    #[test]
    fn editor_abre_na_linha() {
        assert_eq!(argumentos_na_linha("idea", "/x/a.rs", Some(12)), vec!["--line", "12", "/x/a.rs"]);
        assert_eq!(argumentos_na_linha("/opt/idea/bin/idea.sh", "/x/a.rs", Some(3)), vec!["--line", "3", "/x/a.rs"]);
        assert_eq!(argumentos_na_linha("code", "/x/a.rs", Some(7)), vec!["--goto", "/x/a.rs:7"]);
        assert_eq!(argumentos_na_linha("idea", "/x/a.rs", None), vec!["/x/a.rs"]);
        assert_eq!(argumentos_na_linha("vim", "/x/a.rs", Some(7)), vec!["/x/a.rs"]);
    }

    #[test]
    fn hoje_no_formato_do_nucleo() {
        let h = hoje();
        assert_eq!(h.len(), 10, "{h}");
        assert!(h.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() }), "{h}");
    }
}
