/* Dedicated prefix only. Wine 12 win32u/sysparams.c reads volatile entries
 * before the normal WindowMetrics values. No writes to persistent keys. */
#include <windows.h>
#include <wchar.h>
#define METRICS L"Control Panel\\Desktop\\WindowMetrics"

static BOOL fonts(void)
{
    HKEY src, dst;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, METRICS, 0, KEY_QUERY_VALUE, &src)) return FALSE;
    if (RegCreateKeyExW(HKEY_CURRENT_USER, L"Software\\Wine\\Temporary System Parameters\\" METRICS,
                        0, NULL, REG_OPTION_VOLATILE, KEY_SET_VALUE | KEY_QUERY_VALUE,
                        NULL, &dst, NULL)) {
        RegCloseKey(src);
        return FALSE;
    }
    BOOL ok = TRUE;
    const WCHAR *names[] = { L"MenuFont", L"StatusFont", L"IconFont" };
    for (size_t i = 0; i < ARRAYSIZE(names); ++i) {
        LOGFONTW face;
        DWORD type, size = sizeof(face);
        if (RegQueryValueExW(dst, names[i], NULL, NULL, NULL, NULL) != ERROR_FILE_NOT_FOUND) continue;
        if (RegQueryValueExW(src, names[i], NULL, &type, (BYTE*)&face, &size) ||
            type != REG_BINARY || size != sizeof(face) ||
            wcsncmp(face.lfFaceName, L"Tahoma", LF_FACESIZE)) continue;
        /* Preserve point size, weight, charset and DPI scaling. */
        ZeroMemory(face.lfFaceName, sizeof(face.lfFaceName));
        lstrcpyW(face.lfFaceName, L"NanumGothic");
        if (RegSetValueExW(dst, names[i], 0, REG_BINARY, (BYTE*)&face, sizeof(face))) ok = FALSE;
    }
    RegCloseKey(src);
    RegCloseKey(dst);
    if (ok) {
        DWORD_PTR result;
        HWND shell = FindWindowW(L"Shell_TrayWnd", NULL);
        if (shell) SendMessageTimeoutW(shell, WM_SETTINGCHANGE, SPI_SETNONCLIENTMETRICS,
                                      0, SMTO_ABORTIFHUNG, 300, &result);
    }
    return ok;
}

static int browser(void)
{
    /* WineBrowser splits commands at commas and uses a 256 WCHAR buffer. */
    WCHAR value[255];
    DWORD len = GetEnvironmentVariableW(L"KTN_WEB_COMMAND", value, ARRAYSIZE(value));
    if (!len || len >= ARRAYSIZE(value) || wcschr(value, L',')) return 2;
    DWORD disposition;
    HKEY key;
    if (RegCreateKeyExW(HKEY_CURRENT_USER, L"Software\\Wine\\WineBrowser", 0, NULL,
                        REG_OPTION_VOLATILE, KEY_SET_VALUE, NULL, &key, &disposition)) return 2;
    if (disposition != REG_CREATED_NEW_KEY) {
        RegCloseKey(key);
        return 4; /* Existing user preference wins. */
    }
    BOOL ok = !RegSetValueExW(key, L"Browsers", 0, REG_SZ, (BYTE*)value, (len + 1) * sizeof(WCHAR));
    RegCloseKey(key);
    return ok ? 0 : 2;
}

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE prev, WCHAR *line, int show)
{
    (void)instance; (void)prev; (void)line; (void)show;
    BOOL configured = fonts();
    return (configured ? 0 : 1) | browser();
}
