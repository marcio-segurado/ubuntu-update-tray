use ksni::{menu::StandardItem, MenuItem, Tray, TrayService};
use notify_rust::{Notification, Timeout};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Default, Clone)]
struct UpdateStatus {
    apt: usize,
    snap: usize,
    flatpak: usize,
}

impl UpdateStatus {
    fn total(&self) -> usize {
        self.apt + self.snap + self.flatpak
    }

    fn summary_text(&self) -> String {
        if self.total() == 0 {
            "Sistema atualizado".to_string()
        } else {
            format!(
                "{} atualizações (APT: {}, Snap: {}, Flatpak: {})",
                self.total(),
                self.apt,
                self.snap,
                self.flatpak
            )
        }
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

        vec![
            StandardItem {
                label: status.summary_text(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Atualizar Agora (Terminal)".into(),
                enabled: status.total() > 0,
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

fn check_apt() -> usize {
    Command::new("apt")
        .args(["list", "--upgradable"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0)
}

fn check_snap() -> usize {
    Command::new("snap")
        .args(["refresh", "--list"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0)
}

fn check_flatpak() -> usize {
    Command::new("flatpak")
        .args(["remote-ls", "--updates"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0)
}

fn check_all_updates() -> UpdateStatus {
    UpdateStatus {
        apt: check_apt(),
        snap: check_snap(),
        flatpak: check_flatpak(),
    }
}

fn spawn_terminal() -> Option<Child> {
    let upgrade_cmd = "sudo apt update && sudo apt upgrade -y; sudo snap refresh; flatpak update -y; echo 'Concluído! Pressione Enter para fechar.'; read";

    let terminals: [(&str, &[&str]); 4] = [
        ("ptyxis", &["--", "bash", "-c", upgrade_cmd]),
        ("x-terminal-emulator", &["-e", "bash", "-c", upgrade_cmd]),
        ("gnome-terminal", &["--", "bash", "-c", upgrade_cmd]),
        ("kgx", &["-e", "bash", "-c", upgrade_cmd]),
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
            // Aguarda o usuário finalizar a atualização e fechar o terminal
            let _ = child.wait();

            // Reavalia os pacotes imediatamente após fechar o terminal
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
        "APT: {} | Snap: {} | Flatpak: {}\nClique no botão abaixo para abrir o terminal.",
        status_snapshot.apt, status_snapshot.snap, status_snapshot.flatpak
    );

    if let Ok(handle) = Notification::new()
        .summary("Atualizações Disponíveis no Sistema")
        .body(&body)
        .icon("software-update-available")
        .action("upgrade", "Atualizar Agora")
        .timeout(Timeout::Milliseconds(15000))
        .show()
    {
        handle.wait_for_action(|action| {
            if action == "upgrade" {
                launch_terminal_and_refresh(status, handle_ref);
            }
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

        // Checa automaticamente a cada 2 horas
        thread::sleep(Duration::from_secs(7200));
    }
}
