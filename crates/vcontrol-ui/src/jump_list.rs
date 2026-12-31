//! One localized task shared by the pinned and running application.
use windows::core::{w, Interface, Result, HSTRING, PCWSTR, PROPVARIANT};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::{PropVariantChangeType, PROPVAR_CHANGE_FLAGS};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW,
    SetCurrentProcessExplicitAppUserModelID, ShellLink,
};

const APP_ID: PCWSTR = w!("bykyo.VControl");

pub fn set_process_id() {
    if let Err(err) = unsafe { SetCurrentProcessExplicitAppUserModelID(APP_ID) } {
        eprintln!("AppUserModelID: {err}");
    }
}

fn shutdown_link(label: &str) -> Result<IShellLinkW> {
    let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&exe)?;
        link.SetArguments(w!("--shutdown"))?;
        link.SetIconLocation(&exe, 0)?;
        let props: IPropertyStore = link.cast()?;
        let mut title = PROPVARIANT::default();
        PropVariantChangeType(
            &mut title,
            &PROPVARIANT::from(label),
            PROPVAR_CHANGE_FLAGS(0),
            VT_LPWSTR,
        )?;
        props.SetValue(&PKEY_Title, &title)?;
        props.Commit()?;
        Ok(link)
    }
}

/// Called on the UI's COM STA at startup and on language changes.
pub fn register(label: &str) -> Result<()> {
    let link = shutdown_link(label)?;
    unsafe {
        let tasks: IObjectCollection =
            CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        tasks.AddObject(&link)?;
        let list: ICustomDestinationList =
            CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        list.SetAppID(APP_ID)?;
        let mut slots = 0;
        let _removed: IObjectArray = list.BeginList(&mut slots)?;
        let result = list.AddUserTasks(&tasks).and_then(|_| list.CommitList());
        if result.is_err() {
            let _ = list.AbortList();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToString;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    #[test]
    fn shell_link_roundtrips_localized_title_and_shutdown_arguments() -> Result<()> {
        // Exercise the real Shell Link property store without publishing a Jump List.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = check_link_properties();
            CoUninitialize();
            result
        }
    }

    unsafe fn check_link_properties() -> Result<()> {
        use crate::i18n::{strings, Lang};
        for lang in [Lang::Tr, Lang::En] {
            let label = strings(lang).tray_quit;
            let link = shutdown_link(label)?;
            let props: IPropertyStore = link.cast()?;
            let mut title = [0u16; 128];
            PropVariantToString(&props.GetValue(&PKEY_Title)?, &mut title)?;
            assert_eq!(
                String::from_utf16_lossy(&title).trim_end_matches('\0'),
                label
            );
            let mut args = [0u16; 64];
            link.GetArguments(&mut args)?;
            assert_eq!(
                String::from_utf16_lossy(&args).trim_end_matches('\0'),
                "--shutdown"
            );
            let mut icon = [0u16; 1024];
            let mut index = -1;
            link.GetIconLocation(&mut icon, &mut index)?;
            assert_eq!(index, 0);
            assert_ne!(icon[0], 0);
        }
        Ok(())
    }
}
