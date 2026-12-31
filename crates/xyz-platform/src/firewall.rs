//! 防火墙规则（对齐 `main.go`）：手机联动需要入站放行；需管理员权限，失败静默（非阻断）。

use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub fn try_add_rule(port: u16) {
    thread::spawn(move || {
        let port = port.to_string();
        let mut cmd = Command::new("netsh");
        cmd.args([
            "advfirewall",
            "firewall",
            "add",
            "rule",
            &format!("name=ComfyUI XYZ Web {port}"),
            "dir=in",
            "action=allow",
            "protocol=TCP",
            &format!("localport={port}"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let _ = cmd.spawn().map(|mut child| {
            for _ in 0..100 {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
            let _ = child.kill();
        });
    });
}
