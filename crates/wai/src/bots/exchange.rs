//! Portable profiles use an allowlist. No service credentials, shell checks, agents,
//! permissions, conversation history, pending work or execution receipts cross projects.
use super::model::{Bot, Look, Profile};
use super::routines::{Days, Routine, When};
use super::tools::Skill;
use super::{Bots, Page};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write as _, path::Path};

const MAX_BYTES: usize = 1_048_576;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Portable {
    version: u8,
    pub name: String,
    pub role: String,
    pub instructions: String,
    pub look: Look,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub memory: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<Skill>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automations: Vec<Automation>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Automation {
    title: String,
    task: String,
    when: When,
}

pub(super) struct Preview {
    pub filename: String,
    pub bytes: usize,
    pub data: Portable,
}

fn read(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_BYTES).then_some(bytes)
}

pub(super) fn read_markdown(path: &Path) -> Option<String> {
    if !path.extension()?.eq_ignore_ascii_case("md") {
        return None;
    }
    let content = String::from_utf8(read(path)?).ok()?;
    (!content.trim().is_empty()).then_some(content)
}

impl Preview {
    pub fn open(path: &Path) -> Option<Self> {
        let filename = path.file_name()?.to_string_lossy().to_string();
        let (data, bytes) = if path.extension()?.eq_ignore_ascii_case("waibot") {
            let bytes = read(path)?;
            let p: Portable = serde_json::from_slice(&bytes).ok()?;
            let l = p.look;
            if !matches!(p.version, 1 | 2)
                || l.shape >= 5
                || l.color >= 7
                || l.eyes >= 5
                || l.trim >= 4
                || l.finish >= 4
                || l.refraction.is_some_and(|r| r > 100)
                || p.instructions.trim().is_empty()
                || p.automations.iter().any(|a| !valid_when(&a.when))
            {
                return None;
            }
            (p, bytes.len())
        } else {
            let instructions = read_markdown(path)?;
            let size = instructions.len();
            let name = if matches!(filename.as_str(), "SOUL.md" | "AGENTS.md") {
                path.parent()?.file_name()?
            } else {
                path.file_stem()?
            }
            .to_string_lossy()
            .to_string();
            (
                Portable {
                    version: 1,
                    name,
                    role: "Instruções importadas".into(),
                    instructions,
                    look: Look::default(),
                    memory: String::new(),
                    skills: vec![],
                    automations: vec![],
                },
                size,
            )
        };
        Some(Self {
            filename,
            bytes,
            data,
        })
    }
}

fn valid_when(when: &When) -> bool {
    match when {
        When::Agenda(s) => {
            !matches!(s.days,Days::Weekly(day) if day>6)
                && !s.times.is_empty()
                && s.times.iter().all(|t| *t < 1440)
        }
        When::Once(s) => chrono::DateTime::from_timestamp(s.at, 0).is_some(),
        When::Event(e) => e
            .filters
            .iter()
            .all(|f| !f.value.starts_with('-') && !f.value.contains('\0')),
        When::Webhook(w) => !w.topic.contains('\0') && w.topic.len() <= 120,
        When::Every(_) => true,
    }
}

impl Bots {
    pub(super) fn package(&self) -> Option<Vec<u8>> {
        let p = &self.store.bots.get(self.focus)?.current.profile;
        let parts = &self.transfer;
        let automations = if parts.automations {
            self.store
                .routines
                .iter()
                .filter(|r| r.bot == self.focus)
                .map(|r| Automation {
                    title: r.title.clone(),
                    task: r.task.clone(),
                    when: r.when(),
                })
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let mut skills = if parts.skills {
            p.access.skills.clone()
        } else {
            vec![]
        };
        for s in &mut skills {
            s.enabled = false;
        }
        let memory = if parts.memory {
            p.memory.clone()
        } else {
            String::new()
        };
        let portable = Portable {
            version: if automations.is_empty() && skills.is_empty() && memory.is_empty() {
                1
            } else {
                2
            },
            name: if parts.identity {
                p.name.clone()
            } else {
                String::new()
            },
            role: p.role.clone(),
            instructions: p.instructions.clone(),
            look: if parts.identity {
                p.look
            } else {
                Look::default()
            },
            memory,
            skills,
            automations,
        };
        serde_json::to_vec_pretty(&portable).ok()
    }

    pub(super) fn export_profile(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.package() else { return };
        if data.len() > MAX_BYTES {
            return self.warn(
                "O perfil ultrapassa 1 MB. Remova algumas partes antes de salvar.",
                cx,
            );
        }
        let p = &self.store.bots[self.focus].current.profile;
        let filename = if self.transfer.identity {
            format!("{}.waibot", p.handle)
        } else {
            "bot.waibot".into()
        };
        let picked = cx.prompt_for_new_path(&self.project, Some(&filename));
        let project = self.project.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let mut options = fs::OpenOptions::new();
                    options.create_new(true).write(true);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt;
                        options.mode(0o600);
                    }
                    options.open(path)?.write_all(&data)
                })
                .await;
            this.update(cx, |this, cx| {
                if this.project != project {
                    return;
                }
                this.warn(
                    if saved.is_ok() {
                        "Perfil salvo sem conversas, execuções ou permissões."
                    } else {
                        "Não foi possível exportar. Escolha um nome de arquivo novo."
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn import_profile(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.go(Page::Transfer, cx);
        self.choose_profile(false, cx);
    }

    pub(super) fn choose_profile(&self, folder: bool, cx: &mut Context<Self>) {
        let md = self.transfer.markdown;
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(
                if folder {
                    "Escolher pasta com SOUL.md"
                } else if md {
                    "Escolher instruções .md"
                } else {
                    "Escolher .waibot"
                }
                .into(),
            ),
        });
        let project = self.project.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = picked.await else {
                return;
            };
            let Some(mut path) = paths.pop() else { return };
            if folder {
                path.push("SOUL.md");
            }
            this.update(cx, |this, cx| {
                if this.project == project && this.page == Page::Transfer {
                    this.preview_file(path, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn preview_file(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let project = self.project.clone();
        self.transfer.preview = None;
        self.transfer.imported = None;
        self.transfer.request = self.transfer.request.wrapping_add(1);
        let request = self.transfer.request;
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { Preview::open(&path) })
                .await;
            this.update(cx, |this, cx| {
                if this.project != project
                    || this.page != Page::Transfer
                    || this.transfer.request != request
                {
                    return;
                }
                let Some(preview) = result else {
                    return this.warn("Escolha um .waibot ou Markdown válido de até 1 MB.", cx);
                };
                this.transfer.preview = Some(preview);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn import_paused(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.transfer.preview.take() else {
            return;
        };
        let p = preview.data;
        let name = if p.name.trim().is_empty() {
            "Bot importado".into()
        } else {
            p.name
        };
        let mut base: String = name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .take(48)
            .collect::<String>()
            .to_lowercase();
        if base.is_empty() {
            base = "bot".into();
        }
        let mut handle = base.clone();
        let mut n = 2;
        while self
            .store
            .bots
            .iter()
            .any(|b| b.current.profile.handle == handle)
        {
            handle = format!("{base}-{n}");
            n += 1;
        }
        let mut profile = Profile {
            name,
            handle,
            role: p.role,
            instructions: p.instructions,
            memory: p.memory,
            look: p.look,
            review: true,
            ..Profile::default()
        };
        profile.access.skills = p.skills;
        for s in &mut profile.access.skills {
            s.enabled = false;
        }
        let mut bot = Bot::new(profile);
        bot.paused = true;
        let id = self.store.bots.len();
        self.store.bots.push(bot);
        let mut next = self.store.routines.iter().map(|r| r.id).max().unwrap_or(0);
        for a in p.automations {
            next += 1;
            let mut r = Routine::blank(id, next);
            r.title = a.title;
            r.task = a.task;
            r.when = Some(a.when);
            self.store.routines.push(r);
        }
        self.transfer.imported = Some(id);
        self.changed(cx);
    }
}
