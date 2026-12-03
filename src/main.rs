use ksni::{menu::StandardItem, MenuItem, Tray, TrayService};
use notify_rust::{Notification, Timeout};
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Default, Clone)]
struct UpdateStatus {
    apt: Vec<String>,
    snap: Vec<String>,
    flatpak: Vec<String>,
}

impl UpdateStatus {
    fn total(&self) -> usize {
        self.apt.len() + self.snap.len() + self.flatpak.len()
    }

    fn summary_text(&self) -> String {
        if self.total() == 0 {
            "Sistema atualizado".to_string()
        } else {
            format!(
                "{} atualizações (APT: {}, Snap: {}, Flatpak: {})",
                self.total(),
                self.apt.len(),
                self.snap.len(),
                self.flatpak.len()
            )
        }
    }

    fn detailed_report(&self) -> String {
        let mut report = String::new();

        report.push_str(&format!("=== PACOTES APT ({}) ===\n", self.apt.len()));
        if self.apt.is_empty() {
            report.push_str("Nenhuma atualização pendente.\n");
        } else {
            for pkg in &self.apt {
                report.push_str(&format!("• {}\n", pkg));
            }
        }

        report.push_str(&format!("\n=== PACOTES SNAP ({}) ===\n", self.snap.len()));
        if self.snap.is_empty() {
            report.push_str("Nenhuma atualização pendente.\n");
        } else {
            for pkg in &self.snap {
                report.push_str(&format!("• {}\n", pkg));
            }
        }

        report.push_str(&format!("\n=== PACOTES FLATPAK ({}) ===\n", self.flatpak.len()));
        if self.flatpak.is_empty() {
            report.push_str("Nenhuma atualização pendente.\n");
        } else {
            for pkg in &self.flatpak {
                report.push_str(&format!("• {}\n", pkg));
            }
        }

        report
    }
}

struct UpdateTray {
    status: Arc<Mutex<UpdateStatus>>,
    handle_ref: Arc<Mutex<Option<ksni::Handle<UpdateTray>>>>,
}

impl Tray for UpdateTray {
    fn id(&self) -> String {
        "ubuntu-rust-update-tray".into()
    }

    fn icon_name(&self) -> String {
        let total = self.status.lock().unwrap().total();
        if total > 0 {
            "software-update-available".into()
        } else {
            "emblem-default".into()
        }
    }

    fn title(&self) -> String {
        self.status.lock().unwrap().summary_text()
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let status = self.status.lock().unwrap().clone();
        let has_updates = status.total() > 0;

        vec![
            StandardItem {
                label: status.summary_text(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Ver Detalhes das Atualizações".into(),
                enabled: has_updates,
                activate: Box::new(|tray: &mut Self| {
                    show_details_modal(
                        Arc::clone(&tray.status),
                        Arc::clone(&tray.handle_ref),
                    );
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Atualizar Agora (Terminal)".into(),
                enabled: has_updates,
                activate: Box::new(|tray: &mut Self| {
                    launch_terminal_and_refresh(
                        Arc::clone(&tray.status),
                        Arc::clone(&tray.handle_ref),
                    );
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Verificar Novamente".into(),
                activate: Box::new(|tray: &mut Self| {
                    let new_status = check_all_updates();
                    *tray.status.lock().unwrap() = new_status;
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Sair".into(),
                activate: Box::new(|_| std::process::exit(0)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn check_apt() -> Vec<String> {
    Command::new("apt")
        .args(["list", "--upgradable"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .filter(|l| !l.trim().is_empty())
                .map(|l| {
                    let parts: Vec<String> = l.split_whitespace().map(String::from).collect();
                    if parts.len() >= 2 {
                        let name = parts[0].split('/').next().unwrap_or(&parts[0]);
                        format!("{} ({})", name, parts[1])
                    } else {
                        l.to_string()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn check_snap() -> Vec<String> {
    Command::new("snap")
        .args(["refresh", "--list"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .filter(|l| !l.trim().is_empty())
                .map(|l| {
                    let parts: Vec<String> = l.split_whitespace().map(String::from).collect();
                    if parts.len() >= 2 {
                        format!("{} ({})", parts[0], parts[1])
                    } else {
                        l.to_string()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn check_flatpak() -> Vec<String> {
    Command::new("flatpak")
        .args(["remote-ls", "--updates"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn check_all_updates() -> UpdateStatus {
    UpdateStatus {
        apt: check_apt(),
        snap: check_snap(),
        flatpak: check_flatpak(),
    }
}

fn show_details_modal(
    status: Arc<Mutex<UpdateStatus>>,
    handle_ref: Arc<Mutex<Option<ksni::Handle<UpdateTray>>>>,
) {
    thread::spawn(move || {
        let report = status.lock().unwrap().detailed_report();

        let child = Command::new("zenity")
            .args([
                "--text-info",
                "--title=Atualizações Disponíveis",
                "--width=560",
                "--height=420",
                "--ok-label=Atualizar Agora",
                "--cancel-label=Fechar",
            ])
            .stdin(Stdio::piped())
            .spawn();

        if let Ok(mut proc) = child {
            if let Some(mut stdin) = proc.stdin.take() {
                let _ = stdin.write_all(report.as_bytes());
            }

            if let Ok(exit_status) = proc.wait() {
                if exit_status.success() {
                    launch_terminal_and_refresh(status, handle_ref);
                }
            }
        }
    });
}

fn spawn_terminal() -> Option<Child> {
    let upgrade_cmd = "sudo apt update && sudo apt upgrade -y; sudo snap refresh; flatpak update -y; echo 'Concluído! Pressione Enter para fechar.'; read";

    let terminals = [
        ("ptyxis", vec!["--", "bash", "-c", upgrade_cmd]),
        ("x-terminal-emulator", vec!["-e", "bash", "-c", upgrade_cmd]),
        ("gnome-terminal", vec!["--", "bash", "-c", upgrade_cmd]),
        ("kgx", vec!["-e", "bash", "-c", upgrade_cmd]),
    ];

    for (term, args) in terminals {
        if let Ok(child) = Command::new(term).args(args).spawn() {
            return Some(child);
        }
    }
    None
}

fn launch_terminal_and_refresh(
    status: Arc<Mutex<UpdateStatus>>,
    handle_ref: Arc<Mutex<Option<ksni::Handle<UpdateTray>>>>,
) {
    thread::spawn(move || {
        if let Some(mut child) = spawn_terminal() {
            let _ = child.wait();

            let updated = check_all_updates();
            *status.lock().unwrap() = updated;

            if let Some(handle) = handle_ref.lock().unwrap().as_ref() {
                handle.update(|_| {});
            }
        }
    });
}

fn send_interactive_notification(
    status_snapshot: &UpdateStatus,
    status: Arc<Mutex<UpdateStatus>>,
    handle_ref: Arc<Mutex<Option<ksni::Handle<UpdateTray>>>>,
) {
    let body = format!(
        "APT: {} | Snap: {} | Flatpak: {}\nEscolha uma ação abaixo.",
        status_snapshot.apt.len(),
        status_snapshot.snap.len(),
        status_snapshot.flatpak.len()
    );

    if let Ok(handle) = Notification::new()
        .summary("Atualizações Disponíveis no Sistema")
        .body(&body)
        .icon("software-update-available")
        .action("details", "Ver Detalhes")
        .action("upgrade", "Atualizar Agora")
        .timeout(Timeout::Milliseconds(15000))
        .show()
    {
        handle.wait_for_action(|action| match action {
            "details" => show_details_modal(status, handle_ref),
            "upgrade" => launch_terminal_and_refresh(status, handle_ref),
            _ => {}
        });
    }
}

fn main() {
    let status = Arc::new(Mutex::new(UpdateStatus::default()));
    let handle_ref = Arc::new(Mutex::new(None));

    let tray_service = TrayService::new(UpdateTray {
        status: Arc::clone(&status),
        handle_ref: Arc::clone(&handle_ref),
    });

    let handle = tray_service.handle();
    *handle_ref.lock().unwrap() = Some(handle.clone());
    tray_service.spawn();

    let mut last_notified_total = 0;

    loop {
        let current = check_all_updates();
        let total = current.total();

        *status.lock().unwrap() = current.clone();
        handle.update(|_| {});

        if total > 0 && total != last_notified_total {
            last_notified_total = total;
            let status_clone = current.clone();
            let status_arc = Arc::clone(&status);
            let handle_arc = Arc::clone(&handle_ref);

            thread::spawn(move || {
                send_interactive_notification(&status_clone, status_arc, handle_arc);
            });
        } else if total == 0 {
            last_notified_total = 0;
        }

        thread::sleep(Duration::from_secs(7200));
    }
}
