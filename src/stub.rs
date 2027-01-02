//! Atomic ESP kernel/initrd sync and systemd-boot entry management.
//!//! Layout modelled on systemd-boot + kernel-install(8) conventions:
//!
//! ```text
//! <esp>/EFI/Linux/            kernel + initrd payloads
//! <esp>/loader/entries/*.conf boot entry fragments
//! <esp>/loader/loader.conf    optional default/timeout
//! ```
//!
//! All filesystem access goes through [`Fs`] rooted at a base
//! directory so the whole pipeline is fixture-testable offline.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Filesystem root the ESP tree is relative to (`/` live, fixture dir in tests).
#[derive(Debug, Clone)]
pub struct Fs {
    /// Base directory; all public paths are joined under it.
    pub root: PathBuf,
}

impl Fs {
    /// Live filesystem rooted at `/`.
    pub fn live() -> Self {
        Self {
            root: PathBuf::from("/"),
        }
    }

    /// Filesystem rooted at `root` (tests, chroots, installer envs).
    pub fn at(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel.trim_start_matches('/'))
    }

    /// Read a file to string (trimmed). `None` when absent.
    pub fn read(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.p(rel))
            .ok()
            .map(|s| s.trim_end().to_string())
    }

    /// Create parent dirs and write `data` to `rel`.
    pub fn write(&self, rel: &str, data: &[u8]) -> io::Result<()> {
        let p = self.p(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&p, data)
    }

    /// Copy `src` (absolute host path) to `rel` under the root.
    pub fn copy_in(&self, src: &Path, rel: &str) -> io::Result<u64> {
        let p = self.p(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, &p)
    }

    /// List file names in `rel` dir (non-recursive). Empty when absent.
    pub fn list(&self, rel: &str) -> Vec<String> {
        fs::read_dir(self.p(rel))
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether `rel` exists.
    pub fn exists(&self, rel: &str) -> bool {
        self.p(rel).exists()
    }

    /// Remove `rel` if present.
    pub fn remove(&self, rel: &str) -> io::Result<()> {
        let p = self.p(rel);
        if p.is_dir() {
            fs::remove_dir_all(&p)
        } else {
            match fs::remove_file(&p) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            }
        }
    }

    /// Rename within the root; replaces destination atomically where the
    /// platform allows (same-dir rename is atomic on POSIX).
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        fs::rename(self.p(from), self.p(to))
    }
}

/// A kernel + initrd pair discovered on the source system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelImage {
    /// Kernel release string, e.g. `6.12.1-sigmaos`.
    pub release: String,
    /// Absolute path of the kernel image (vmlinuz/bzImage).
    pub kernel_path: PathBuf,
    /// Absolute path of the matching initrd, if any.
    pub initrd_path: Option<PathBuf>,
}

/// Errors from sync/entry operations.
#[derive(Debug, thiserror::Error)]
pub enum StubError {
    /// A required source file is missing.
    #[error("missing source: {0}")]
    MissingSource(String),
    /// No kernel images discovered in the source dir.
    #[error("no kernels found under {0}")]
    NoKernels(String),
    /// Entry file is malformed.
    #[error("malformed boot entry {0}: {1}")]
    BadEntry(String, String),
    /// Filesystem error.
    #[error("io: {0}")]
    Io(#[from] io::Error),
}

/// Discover kernels under a modules dir (`/lib/modules`).
///
/// For each `<release>/vmlinuz` (or `bzImage`) with an optional
/// `initrd.img-<release>` sibling we emit a [`KernelImage`].
/// Releases sort newest-first by string ordering of the release dir
/// name (kernel releases are not semver; lexical is what
/// kernel-install effectively relies on via file mtime — we sort by
/// name and let callers prefer explicit order).
pub fn discover_kernels(modules_dir: &Path) -> io::Result<Vec<KernelImage>> {
    let mut out = Vec::new();
    let rd = match fs::read_dir(modules_dir) {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let release = e.file_name().to_string_lossy().into_owned();
        let dir = e.path();
        let kernel = ["vmlinuz", "bzImage", "vmlinux"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file());
        let Some(kernel_path) = kernel else { continue };
        let initrd = [format!("initrd.img-{release}"), "initrd.img".to_string()]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file());
        out.push(KernelImage {
            release,
            kernel_path,
            initrd_path: initrd,
        });
    }
    out.sort_by(|a, b| b.release.cmp(&a.release));
    Ok(out)
}

/// systemd-boot entry fragment for one kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootEntry {
    /// Entry id (filename stem), e.g. `sigmaos-6.12.1-sigmaos`.
    pub id: String,
    /// Human title shown in the boot menu.
    pub title: String,
    /// Kernel command line.
    pub options: String,
    /// EFI-relative kernel path, e.g. `\EFI\Linux\vmlinuz-6.12.1-sigmaos.efi`.
    pub linux: String,
    /// EFI-relative initrd path, when present.
    pub initrd: Option<String>,
}

impl BootEntry {
    /// Render the `.conf` fragment.
    pub fn render(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("title {}\n", self.title));
        s.push_str(&format!("linux {}\n", self.linux));
        if let Some(i) = &self.initrd {
            s.push_str(&format!("initrd {}\n", i));
        }
        for opt in self.options.split_whitespace() {
            s.push_str(&format!("options {opt}\n"));
        }
        s
    }

    /// Parse a `.conf` fragment back (for update/dedup).
    pub fn parse(text: &str) -> Result<Self, StubError> {
        let mut title = None;
        let mut linux = None;
        let mut initrd = None;
        let mut options = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut it = line.splitn(2, char::is_whitespace);
            let key = it.next().unwrap_or("");
            let val = it.next().unwrap_or("").trim();
            match key {
                "title" => title = Some(val.to_string()),
                "linux" => linux = Some(val.to_string()),
                "initrd" => initrd = Some(val.to_string()),
                "options" => options.push(val.to_string()),
                _ => {}
            }
        }
        let linux = linux.ok_or_else(|| StubError::BadEntry("?".into(), "missing linux".into()))?;
        Ok(Self {
            id: String::new(),
            title: title.unwrap_or_else(|| "SigmaOS".into()),
            options: options.join(" "),
            linux,
            initrd,
        })
    }
}

/// Plan for syncing one kernel image onto the ESP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPlan {
    /// Kernel payload destination (ESP-relative).
    pub kernel_dest: String,
    /// Initrd destination, if any.
    pub initrd_dest: Option<String>,
    /// Boot entry destination.
    pub entry_dest: String,
    /// Rendered entry content.
    pub entry_text: String,
}

/// Build the sync plan for `img` — pure, no IO.
pub fn plan_sync(img: &KernelImage, cmdline: &str, entry_prefix: &str) -> SyncPlan {
    let safe_release = img.release.replace(['/', '\\', ' '], "-");
    let kernel_dest = format!("EFI/Linux/vmlinuz-{safe_release}.efi");
    let initrd_dest = img
        .initrd_path
        .as_ref()
        .map(|_| format!("EFI/Linux/initrd-{safe_release}.img"));
    let entry_dest = format!("loader/entries/{entry_prefix}-{safe_release}.conf");
    let linux_efi = format!("\\EFI\\Linux\\vmlinuz-{safe_release}.efi");
    let initrd_efi = initrd_dest
        .as_ref()
        .map(|_| format!("\\EFI\\Linux\\initrd-{safe_release}.img"));
    let entry = BootEntry {
        id: format!("{entry_prefix}-{safe_release}"),
        title: format!("SigmaOS {release}", release = img.release),
        options: cmdline.to_string(),
        linux: linux_efi,
        initrd: initrd_efi,
    };
    SyncPlan {
        kernel_dest,
        initrd_dest,
        entry_dest,
        entry_text: entry.render(),
    }
}

/// Execute a [`SyncPlan`]: copy payloads, write the entry. Atomic-ish:
/// payload copied to `*.tmp` then renamed; entry written via tmp+rename.
pub fn apply_sync(fs: &Fs, img: &KernelImage, plan: &SyncPlan) -> Result<(), StubError> {
    if !img.kernel_path.is_file() {
        return Err(StubError::MissingSource(
            img.kernel_path.display().to_string(),
        ));
    }
    // Payload: copy to temp name then rename into place.
    let tmp_k = format!("{}.tmp", plan.kernel_dest);
    fs.copy_in(&img.kernel_path, &tmp_k)?;
    fs.rename(&tmp_k, &plan.kernel_dest)?;
    if let (Some(src), Some(dst)) = (&img.initrd_path, &plan.initrd_dest) {
        let tmp_i = format!("{dst}.tmp");
        fs.copy_in(src, &tmp_i)?;
        fs.rename(&tmp_i, dst)?;
    }
    // Entry: tmp + rename so bootloaders never see a half-written conf.
    let tmp_e = format!("{}.tmp", plan.entry_dest);
    fs.write(&tmp_e, plan.entry_text.as_bytes())?;
    fs.rename(&tmp_e, &plan.entry_dest)?;
    Ok(())
}

/// Remove boot entries (and payloads) for releases no longer present.
/// Returns the list of entry ids removed. `keep` = set of entry ids
/// that must survive (typically ids for currently-installed kernels).
pub fn prune_entries(fs: &Fs, keep: &[String]) -> Result<Vec<String>, StubError> {
    let mut removed = Vec::new();
    for name in fs.list("loader/entries") {
        if !name.ends_with(".conf") {
            continue;
        }
        let id = name.trim_end_matches(".conf").to_string();
        if keep.contains(&id) {
            continue;
        }
        fs.remove(&format!("loader/entries/{name}"))?;
        removed.push(id);
    }
    Ok(removed)
}

/// Sync every discovered kernel; returns per-kernel plans applied.
/// `cmdline` is the shared kernel command line; `entry_prefix` the
/// entry filename prefix (e.g. `sigmaos`).
pub fn sync_all(
    fs: &Fs,
    kernels: &[KernelImage],
    cmdline: &str,
    entry_prefix: &str,
    dry_run: bool,
) -> Result<Vec<SyncPlan>, StubError> {
    if kernels.is_empty() {
        return Err(StubError::NoKernels("(none)".into()));
    }
    let mut plans = Vec::new();
    for img in kernels {
        let plan = plan_sync(img, cmdline, entry_prefix);
        if !dry_run {
            apply_sync(fs, img, &plan)?;
        }
        plans.push(plan);
    }
    if !dry_run {
        let keep: Vec<String> = plans
            .iter()
            .map(|p| {
                p.entry_dest
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(".conf")
                    .to_string()
            })
            .collect();
        prune_entries(fs, &keep)?;
    }
    Ok(plans)
}

/// Human-readable plan listing for `--dry-run`.
pub fn plans_text(plans: &[SyncPlan]) -> String {
    let mut s = String::new();
    for p in plans {
        s.push_str(&format!("kernel -> {}\n", p.kernel_dest));
        if let Some(i) = &p.initrd_dest {
            s.push_str(&format!("initrd -> {i}\n"));
        }
        s.push_str(&format!("entry  -> {}\n", p.entry_dest));
    }
    s
}

/// Parsed `loader/loader.conf` — systemd-boot configuration.
///
/// Only the fields SigmaOS needs are managed; unknown lines are preserved
/// verbatim so that `read → modify one field → write` is safe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoaderConf {
    /// Default entry id (the file basename without `.conf` extension).
    pub default: Option<String>,
    /// Boot menu timeout in seconds.  `None` preserves the existing value;
    /// `Some(0)` means "auto" (boot immediately).
    pub timeout: Option<u32>,
    /// `console-mode` setting (`auto`, `keep`, or a number).
    pub console_mode: Option<String>,
    /// Verbatim unknown lines, preserved on round-trip.
    pub extra_lines: Vec<String>,
}

impl LoaderConf {
    /// Parse `loader.conf` text, preserving unknown lines.
    pub fn parse(text: &str) -> Self {
        let mut cfg = LoaderConf::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                cfg.extra_lines.push(line.to_string());
                continue;
            }
            let (key, value) = match line.split_once(|c: char| c.is_whitespace()) {
                Some((k, v)) => (k.trim(), v.trim()),
                None => {
                    cfg.extra_lines.push(line.to_string());
                    continue;
                }
            };
            match key {
                "default" => cfg.default = Some(value.to_string()),
                "timeout" => cfg.timeout = value.parse().ok(),
                "console-mode" => cfg.console_mode = Some(value.to_string()),
                _ => cfg.extra_lines.push(line.to_string()),
            }
        }
        cfg
    }

    /// Render to `loader.conf` text.  Known fields are written first in a
    /// deterministic order; unknown lines follow.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if let Some(ref d) = self.default {
            out.push_str(&format!("default {d}\n"));
        }
        if let Some(t) = self.timeout {
            out.push_str(&format!("timeout {t}\n"));
        }
        if let Some(ref cm) = self.console_mode {
            out.push_str(&format!("console-mode {cm}\n"));
        }
        for line in &self.extra_lines {
            if !line.is_empty() {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }
}

/// Read, optionally update, and write back `loader/loader.conf` on the ESP.
///
/// Only the fields supplied in `update` are changed; `None` fields are left
/// unchanged from the existing file.  If the file does not exist an empty
/// `LoaderConf` is used as the base.
///
/// Returns the resulting `LoaderConf` for inspection / logging.
pub fn update_loader_conf(
    fs: &Fs,
    default: Option<&str>,
    timeout: Option<u32>,
    console_mode: Option<&str>,
    dry_run: bool,
) -> Result<LoaderConf, StubError> {
    let rel = "loader/loader.conf";
    let mut cfg = match fs.read(rel) {
        Some(text) => LoaderConf::parse(&text),
        None => LoaderConf::default(),
    };
    if let Some(d) = default {
        cfg.default = Some(d.to_string());
    }
    if let Some(t) = timeout {
        cfg.timeout = Some(t);
    }
    if let Some(cm) = console_mode {
        cfg.console_mode = Some(cm.to_string());
    }
    if !dry_run {
        fs.write(rel, cfg.render().as_bytes())?;
    }
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs as stdfs;

    fn fixture_mod(dir: &Path) -> PathBuf {
        let m = dir.join("lib/modules");
        for rel in [
            "6.12.1-sigmaos/vmlinuz",
            "6.12.1-sigmaos/initrd.img-6.12.1-sigmaos",
            "6.11.0-sigmaos/vmlinuz",
            "6.11.0-sigmaos/bzImage",
        ] {
            let p = m.join(rel);
            stdfs::create_dir_all(p.parent().unwrap()).unwrap();
            stdfs::write(&p, b"fake-kernel-bytes").unwrap();
        }
        // 6.11.0 has both vmlinuz and bzImage — vmlinuz wins
        m
    }

    #[test]
    fn discovers_kernels_sorted_newest_first() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let m = fixture_mod(&dir);
        // Act
        let ks = discover_kernels(&m).unwrap();
        // Assert
        assert_eq!(ks.len(), 2);
        assert_eq!(ks[0].release, "6.12.1-sigmaos");
        assert!(ks[0].initrd_path.is_some());
        assert_eq!(ks[1].release, "6.11.0-sigmaos");
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_render_parse_roundtrip() {
        // Arrange
        let e = BootEntry {
            id: "sigmaos-6.12.1".into(),
            title: "SigmaOS 6.12.1".into(),
            options: "root=/dev/sda1 quiet".into(),
            linux: "\\EFI\\Linux\\vmlinuz-6.12.1.efi".into(),
            initrd: Some("\\EFI\\Linux\\initrd-6.12.1.img".into()),
        };
        // Act
        let text = e.render();
        let back = BootEntry::parse(&text).unwrap();
        // Assert
        assert_eq!(back.title, e.title);
        assert_eq!(back.linux, e.linux);
        assert_eq!(back.initrd, e.initrd);
        assert_eq!(back.options, e.options);
    }

    #[test]
    fn plan_sync_paths_are_efi_styled() {
        // Arrange
        let img = KernelImage {
            release: "6.12.1 sigmaos".into(),
            kernel_path: PathBuf::from("/k"),
            initrd_path: Some(PathBuf::from("/i")),
        };
        // Act
        let p = plan_sync(&img, "root=/dev/x", "sigmaos");
        // Assert — spaces sanitized, EFI backslash paths
        assert!(p.kernel_dest.contains("vmlinuz-6.12.1-sigmaos.efi"));
        assert!(p.entry_text.contains("linux \\EFI\\Linux\\"));
        assert!(p.entry_text.contains("initrd \\EFI\\Linux\\"));
        assert!(p.entry_text.contains("options root=/dev/x"));
    }

    #[test]
    fn apply_sync_copies_and_writes() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub2-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let m = fixture_mod(&dir);
        let esp = dir.join("esp");
        let fs = Fs::at(&esp);
        let ks = discover_kernels(&m).unwrap();
        let img = &ks[0];
        let plan = plan_sync(img, "root=/dev/x", "sigmaos");
        // Act
        apply_sync(&fs, img, &plan).unwrap();
        // Assert
        assert!(fs.exists(&plan.kernel_dest));
        assert!(plan
            .initrd_dest
            .as_ref()
            .map(|d| fs.exists(d))
            .unwrap_or(false));
        assert!(fs.exists(&plan.entry_dest));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_sync_missing_kernel_errors() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub3-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let fs = Fs::at(dir.join("esp"));
        let img = KernelImage {
            release: "9.9".into(),
            kernel_path: PathBuf::from("/nonexistent/vmlinuz"),
            initrd_path: None,
        };
        let plan = plan_sync(&img, "x", "sigmaos");
        // Act
        let res = apply_sync(&fs, &img, &plan);
        // Assert
        assert!(matches!(res, Err(StubError::MissingSource(_))));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_all_prunes_stale_entries() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub4-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let m = fixture_mod(&dir);
        let fs = Fs::at(dir.join("esp"));
        // Pre-seed a stale entry + payload
        fs.write(
            "loader/entries/sigmaos-1.0-old.conf",
            b"title Old\nlinux \\old.efi\n",
        )
        .unwrap();
        fs.write("EFI/Linux/vmlinuz-1.0-old.efi", b"old").unwrap();
        let ks = discover_kernels(&m).unwrap();
        // Act
        let plans = sync_all(&fs, &ks, "root=/dev/x", "sigmaos", false).unwrap();
        // Assert — two fresh entries, stale one pruned
        assert_eq!(plans.len(), 2);
        assert!(!fs.exists("loader/entries/sigmaos-1.0-old.conf"));
        assert!(fs.exists("loader/entries/sigmaos-6.12.1-sigmaos.conf"));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_all_dry_run_writes_nothing() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub5-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let m = fixture_mod(&dir);
        let fs = Fs::at(dir.join("esp"));
        let ks = discover_kernels(&m).unwrap();
        // Act
        let plans = sync_all(&fs, &ks, "root=/dev/x", "sigmaos", true).unwrap();
        // Assert
        assert_eq!(plans.len(), 2);
        assert!(!fs.exists(&plans[0].entry_dest));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_all_no_kernels_errors() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub6-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let fs = Fs::at(dir.join("esp"));
        // Act
        let res = sync_all(&fs, &[], "x", "sigmaos", false);
        // Assert
        assert!(matches!(res, Err(StubError::NoKernels(_))));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_entries_keeps_listed() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigstub7-{}", std::process::id()));
        let _ = stdfs::remove_dir_all(&dir);
        let fs = Fs::at(dir.join("esp"));
        fs.write("loader/entries/a.conf", b"title A\nlinux \\a.efi\n")
            .unwrap();
        fs.write("loader/entries/b.conf", b"title B\nlinux \\b.efi\n")
            .unwrap();
        // Act
        let removed = prune_entries(&fs, &["a".to_string()]).unwrap();
        // Assert
        assert_eq!(removed, vec!["b".to_string()]);
        assert!(fs.exists("loader/entries/a.conf"));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn plans_text_lists_destinations() {
        // Arrange
        let img = KernelImage {
            release: "6.12".into(),
            kernel_path: PathBuf::from("/k"),
            initrd_path: Some(PathBuf::from("/i")),
        };
        let p = plan_sync(&img, "x", "sigmaos");
        // Act
        let t = plans_text(&[p]);
        // Assert
        assert!(t.contains("kernel -> EFI/Linux/"));
        assert!(t.contains("initrd -> EFI/Linux/"));
        assert!(t.contains("entry  -> loader/entries/"));
    }

    // --- LoaderConf tests ---

    #[test]
    fn loader_conf_parse_empty_aaa() {
        // Arrange
        let text = "";
        // Act
        let cfg = LoaderConf::parse(text);
        // Assert
        assert_eq!(cfg, LoaderConf::default());
    }

    #[test]
    fn loader_conf_parse_known_fields_aaa() {
        // Arrange
        let text = "default sigmaos-6.12.1\ntimeout 5\nconsole-mode auto\n";
        // Act
        let cfg = LoaderConf::parse(text);
        // Assert
        assert_eq!(cfg.default.as_deref(), Some("sigmaos-6.12.1"));
        assert_eq!(cfg.timeout, Some(5));
        assert_eq!(cfg.console_mode.as_deref(), Some("auto"));
    }

    #[test]
    fn loader_conf_parse_preserves_unknown_lines_aaa() {
        // Arrange
        let text = "editor yes\ndefault foo\ntimeout 3\n";
        // Act
        let cfg = LoaderConf::parse(text);
        // Assert — unknown line preserved
        assert!(cfg.extra_lines.contains(&"editor yes".to_string()));
        assert_eq!(cfg.default.as_deref(), Some("foo"));
    }

    #[test]
    fn loader_conf_render_roundtrip_aaa() {
        // Arrange
        let original = "default sigmaos-6.12.1\ntimeout 5\nconsole-mode auto\n";
        // Act
        let cfg = LoaderConf::parse(original);
        let rendered = cfg.render();
        // Assert — round-trip preserves all known fields
        assert!(rendered.contains("default sigmaos-6.12.1\n"));
        assert!(rendered.contains("timeout 5\n"));
        assert!(rendered.contains("console-mode auto\n"));
    }

    #[test]
    fn update_loader_conf_creates_file_when_absent_aaa() {
        // Arrange: an ESP with no existing loader.conf
        let dir = std::env::temp_dir().join(format!(
            "sigstub-lc1-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        let _ = stdfs::remove_dir_all(&dir);
        let fs = Fs::at(dir.clone());
        // Act
        let cfg = update_loader_conf(&fs, Some("sigmaos-6.12.1"), Some(5), None, false).unwrap();
        // Assert
        assert_eq!(cfg.default.as_deref(), Some("sigmaos-6.12.1"));
        assert_eq!(cfg.timeout, Some(5));
        assert!(fs.exists("loader/loader.conf"));
        let written = fs.read("loader/loader.conf").unwrap();
        assert!(written.contains("default sigmaos-6.12.1"));
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn update_loader_conf_dry_run_does_not_write_aaa() {
        // Arrange: an ESP with no existing loader.conf
        let dir = std::env::temp_dir().join(format!(
            "sigstub-lc2-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        let _ = stdfs::remove_dir_all(&dir);
        let fs = Fs::at(dir.clone());
        // Act
        update_loader_conf(&fs, Some("sigmaos-6.12.1"), Some(3), None, true).unwrap();
        // Assert — dry run: file not written
        assert!(
            !fs.exists("loader/loader.conf"),
            "dry-run must not write loader.conf"
        );
        let _ = stdfs::remove_dir_all(&dir);
    }

    #[test]
    fn update_loader_conf_partial_update_preserves_other_fields_aaa() {
        // Arrange: an ESP with an existing loader.conf
        let dir = std::env::temp_dir().join(format!(
            "sigstub-lc3-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        let _ = stdfs::remove_dir_all(&dir);
        let fs = Fs::at(dir.clone());
        stdfs::create_dir_all(dir.join("loader")).unwrap();
        stdfs::write(
            dir.join("loader/loader.conf"),
            b"default old-entry\ntimeout 10\nconsole-mode keep\n",
        )
        .unwrap();
        // Act: update only the default, leave timeout and console-mode alone
        let cfg = update_loader_conf(&fs, Some("new-entry"), None, None, false).unwrap();
        // Assert
        assert_eq!(cfg.default.as_deref(), Some("new-entry"));
        assert_eq!(cfg.timeout, Some(10), "timeout must be preserved");
        assert_eq!(
            cfg.console_mode.as_deref(),
            Some("keep"),
            "console-mode must be preserved"
        );
        let _ = stdfs::remove_dir_all(&dir);
    }
}
