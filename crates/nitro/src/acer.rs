//! Acer's firmware, by way of WMI.
use crate::Firmware;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Rpc::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;

/// The only laptop the numbers were tried on.
const MODEL: &str = "Nitro ANV15-51";
const CLASS: &str = "AcerGamingFunction";
const PATIENCE: i32 = 5000;

pub fn known_laptop() -> bool {
    let mut b = [0u16; 128];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"HARDWARE\DESCRIPTION\System\BIOS"), w!("SystemProductName"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) };
    r.is_ok() && String::from_utf16_lossy(&b).trim_end_matches('\0').trim() == MODEL
}

struct Line {
    services: IWbemServices,
    class: IWbemClassObject,
    path: BSTR,
}
impl Line {
    fn new() -> Result<Line> {
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let services = locator.ConnectServer(&BSTR::from(r"root\wmi"), &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(&services, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            let list = services.CreateInstanceEnum(&BSTR::from(CLASS), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
            let (mut one, mut n) = ([None], 0);
            list.Next(PATIENCE, &mut one, &mut n).ok()?;
            let [Some(instance)] = one else { return Err(E_FAIL.into()) };
            let mut path = VARIANT::default();
            instance.Get(w!("__PATH"), 0, &mut path, None, None)?;
            let mut class = None;
            services.GetObject(&BSTR::from(CLASS), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
            Ok(Line { services, class: class.ok_or(E_FAIL)?, path: BSTR::try_from(&path)? })
        }
    }
    fn call(&self, method: &str, input: VARIANT) -> Result<u64> {
        unsafe {
            let name = HSTRING::from(method);
            let (mut form, mut unused) = (None, None);
            self.class.GetMethod(&name, 0, &mut form, &mut unused)?;
            let form = form.ok_or(E_FAIL)?.SpawnInstance(0)?;
            form.Put(w!("gmInput"), 0, &input, 0)?;
            let mut out = None;
            self.services.ExecMethod(&self.path, &BSTR::from(method), WBEM_GENERIC_FLAG_TYPE(0), None, &form, Some(&mut out), None)?;
            let mut v = VARIANT::default();
            out.ok_or(E_FAIL)?.Get(w!("gmOutput"), 0, &mut v, None, None)?;
            // WMI hands out 64 bits as text and 32 as a signed number.
            v.to_string().parse::<i128>().map(|n| n as u64).map_err(|_| E_FAIL.into())
        }
    }
}

/// Connects when it is first asked, and again after something went wrong.
#[derive(Default)]
pub struct Acer(Option<Line>);
impl Acer {
    fn call(&mut self, method: &str, input: VARIANT) -> Option<u64> {
        if self.0.is_none() {
            self.0 = Line::new().map_err(|e| eprintln!("no connection to the firmware: {e}")).ok();
        }
        match self.0.as_ref()?.call(method, input) {
            Ok(v) => Some(v),
            Err(e) => {
                eprintln!("{method}: {e}");
                self.0 = None;
                None
            }
        }
    }
}
impl Firmware for Acer {
    fn setting(&mut self, what: u32) -> Option<u64> {
        self.call("GetGamingMiscSetting", VARIANT::from(what as i32))
    }
    fn sensor(&mut self, what: u32) -> Option<u64> {
        self.call("GetGamingSysInfo", VARIANT::from(what as i32))
    }
    fn choose(&mut self, value: u64) -> Option<u64> {
        self.call("SetGamingMiscSetting", VARIANT::from(value.to_string().as_str()))
    }
}
