//! Windows 注册表公共支撑：RAII 注册表键封装与字符串/双字值读取。

use windows::Win32::Foundation::ERROR_MORE_DATA;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::HKEY;
use windows::Win32::System::Registry::KEY_READ;
use windows::Win32::System::Registry::REG_DWORD;
use windows::Win32::System::Registry::REG_EXPAND_SZ;
use windows::Win32::System::Registry::REG_SZ;
use windows::Win32::System::Registry::REG_VALUE_TYPE;
use windows::Win32::System::Registry::RegCloseKey;
use windows::Win32::System::Registry::RegEnumKeyExW;
use windows::Win32::System::Registry::RegOpenKeyExW;
use windows::Win32::System::Registry::RegQueryValueExW;
use windows::core::PCWSTR;
use windows::core::PWSTR;

use super::win_com::wide_null_terminated;

/// 已打开的只读注册表键：离开作用域自动关闭，避免错误路径泄漏句柄。
pub(crate) struct RegKey {
    handle: HKEY,
}

impl RegKey {
    /// 打开指定根键下的子键（只读）；键不存在或无权限时返回 None。
    pub(crate) fn open(root: HKEY, subkey: &str) -> Option<Self> {
        open_handle(root, subkey).map(|handle| Self { handle })
    }

    /// 打开当前键下的子键（只读）；键不存在或无权限时返回 None。
    pub(crate) fn open_child(&self, name: &str) -> Option<Self> {
        open_handle(self.handle, name).map(|handle| Self { handle })
    }

    /// 枚举当前键的全部子键名称；用于遍历卸载项等平铺子键。
    pub(crate) fn subkeys(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let mut buffer: Vec<u16> = vec![0; 256];
        let mut index = 0u32;
        loop {
            let mut length = buffer.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    self.handle,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_MORE_DATA {
                buffer.resize((length as usize).max(buffer.len()) + 1, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buffer[..length as usize]));
            index += 1;
        }
        names
    }

    /// 读取字符串值（REG_SZ / REG_EXPAND_SZ）；值缺失、类型不符或数据异常时返回 None。
    pub(crate) fn string(&self, name: &str) -> Option<String> {
        let wide_name = wide_null_terminated(name);
        let mut kind = REG_VALUE_TYPE(0);
        let mut byte_len = 0u32;
        let status = unsafe {
            RegQueryValueExW(
                self.handle,
                PCWSTR(wide_name.as_ptr()),
                None,
                Some(&mut kind),
                None,
                Some(&mut byte_len),
            )
        };
        if status != ERROR_SUCCESS || (kind != REG_SZ && kind != REG_EXPAND_SZ) {
            return None;
        }
        // 多留一个 UTF-16 单元兜底未以 0 结尾的脏数据。
        let mut buffer: Vec<u16> = vec![0; (byte_len as usize) / 2 + 1];
        let mut data_len = (buffer.len() * std::mem::size_of::<u16>()) as u32;
        let status = unsafe {
            RegQueryValueExW(
                self.handle,
                PCWSTR(wide_name.as_ptr()),
                None,
                Some(&mut kind),
                Some(buffer.as_mut_ptr() as *mut u8),
                Some(&mut data_len),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let end = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    }

    /// 读取 32 位数值（REG_DWORD）；值缺失、类型不符或长度异常时返回 None。
    pub(crate) fn dword(&self, name: &str) -> Option<u32> {
        let wide_name = wide_null_terminated(name);
        let mut kind = REG_VALUE_TYPE(0);
        let mut value = 0u32;
        let mut data_len = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegQueryValueExW(
                self.handle,
                PCWSTR(wide_name.as_ptr()),
                None,
                Some(&mut kind),
                Some(&mut value as *mut u32 as *mut u8),
                Some(&mut data_len),
            )
        };
        if status != ERROR_SUCCESS || kind != REG_DWORD {
            return None;
        }
        Some(value)
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.handle) };
    }
}

// 打开指定根键下的只读子键句柄；失败返回 None。
fn open_handle(root: HKEY, subkey: &str) -> Option<HKEY> {
    let wide = wide_null_terminated(subkey);
    let mut handle = HKEY::default();
    let status =
        unsafe { RegOpenKeyExW(root, PCWSTR(wide.as_ptr()), Some(0), KEY_READ, &mut handle) };
    if status != ERROR_SUCCESS {
        return None;
    }
    Some(handle)
}
