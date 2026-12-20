/* Non-resident, same-prefix window helper. No titles, drafts, text messages
 * or clipboard APIs. Only the pinned, registered Windows UI image can qualify. */
#define UNICODE 1
#define _UNICODE 1
#include <windows.h>
#include <wchar.h>

enum { VISIBLE=1, RESPONSIVE=2, FOREGROUND=4, HIDDEN=8, MINIMIZED=16,
       MULTIPLE=32, TRAY_REQUEST=64, BAD_ARGS=128 };
static const WCHAR *expected;
static HWND best, icon, receiver;
static DWORD target_pid, shell_pid;
static int rank, count, icons, receivers, ambiguous;

static DWORD pid_of(HWND w) {
    DWORD pid=0;
    if (w) GetWindowThreadProcessId(w,&pid);
    return pid;
}

static BOOL image_of(HWND w, DWORD pid, BOOL explorer) {
    WCHAR path[2048]={0};
    DWORD n=ARRAYSIZE(path);
    if (!pid || pid_of(w)!=pid) return FALSE;
    HANDLE h=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,FALSE,pid);
    if (!h) return FALSE;
    BOOL ok=QueryFullProcessImageNameW(h,0,path,&n);
    CloseHandle(h);
    if (!ok || pid_of(w)!=pid) return FALSE;
    if (!explorer) return !wcsicmp(path,expected);
    return !wcsicmp(path,L"C:\\windows\\explorer.exe") ||
           !wcsicmp(path,L"C:\\windows\\system32\\explorer.exe");
}

static BOOL has_class(HWND w,const WCHAR *name) {
    WCHAR cls[128]={0};
    return GetClassNameW(w,cls,ARRAYSIZE(cls))>0 && !wcscmp(cls,name);
}

/* Qt adds OwnDC for a QSurface::OpenGLSurface. Only the two complete class
 * names measured for this Qt build qualify. The hidden 1x1 context window
 * is excluded by the size, visibility and ownership checks below. */
static BOOL is_qt_window(HWND w) {
    return has_class(w,L"Qt6103QWindowIcon") || has_class(w,L"Qt6103QWindowOwnDCIcon");
}

static BOOL CALLBACK inspect(HWND w, LPARAM child) {
    DWORD pid=pid_of(w);
    if (has_class(w,L"__wine_tray_icon")) {
        if (!image_of(w,shell_pid,TRUE)) ambiguous=1;
        ++icons;
        icon=w;
        return TRUE;
    }
    if (child) return TRUE;
    if (has_class(w,L"Qt6103TrayIconMessageWindowClass")) {
        if (!image_of(w,pid,FALSE)) ambiguous=1;
        ++receivers;
        receiver=w;
        return TRUE;
    }
    if (GetWindow(w,GW_OWNER) || (GetWindowLongW(w,GWL_EXSTYLE)&WS_EX_TOOLWINDOW)) return TRUE;
    if (!is_qt_window(w) || !image_of(w,pid,FALSE)) return TRUE;
    RECT r;
    BOOL minimized=IsIconic(w), visible=IsWindowVisible(w);
    if (!GetWindowRect(w,&r) || (!minimized && (r.right-r.left<220 || r.bottom-r.top<260))) return TRUE;
    int quality=(!visible ? 1 : minimized ? 2 : GetForegroundWindow()==w ? 4 : 3);
    if (quality>rank) { rank=quality;best=w;target_pid=pid; }
    count++;
    return TRUE;
}

static BOOL same_target(void) {
    return image_of(best,target_pid,FALSE) && is_qt_window(best);
}

static BOOL send_icon(UINT msg, WPARAM keys) {
    DWORD_PTR unused=0;
    if (!same_target() || !image_of(receiver,target_pid,FALSE) ||
        !has_class(receiver,L"Qt6103TrayIconMessageWindowClass") ||
        !image_of(icon,shell_pid,TRUE) || !has_class(icon,L"__wine_tray_icon") ||
        pid_of(FindWindowW(L"Shell_TrayWnd",NULL))!=shell_pid) return FALSE;
    RECT r;
    if (!GetClientRect(icon,&r) || r.right<1 || r.bottom<1) return FALSE;
    return !!SendMessageTimeoutW(icon,msg,keys,MAKELPARAM(r.right/2,r.bottom/2),
                               SMTO_BLOCK|SMTO_ABORTIFHUNG,800,&unused);
}

int wmain(int argc,WCHAR **argv) {
    if (argc!=3 || (wcscmp(argv[1],L"inspect") && wcscmp(argv[1],L"focus"))) return BAD_ARGS;
    int state=0;
    BOOL reveal=!wcscmp(argv[1],L"focus");
    expected=argv[2];
    HWND shell=FindWindowW(L"Shell_TrayWnd",NULL);
    shell_pid=pid_of(shell);
    EnumWindows(inspect,0);
    if (shell) EnumChildWindows(shell,inspect,1);
    if (!best || !same_target()) return 0;
    DWORD_PTR value=0;
    if (SendMessageTimeoutW(best,WM_NULL,0,0,SMTO_ABORTIFHUNG|SMTO_BLOCK,1500,&value)) {
        state|=RESPONSIVE;
        if (reveal && count==1 && same_target()) {
            if (IsWindowVisible(best)) {
                if (IsIconic(best)) ShowWindowAsync(best,SW_RESTORE);
                if (same_target() && IsWindowVisible(best)) SetForegroundWindow(best);
            } else if (!ambiguous && icons==1 && receivers==1 && IsWindowVisible(icon)) {
                /* Use the isolated Wine tray's normal activation route. The app
                 * decides which surface to reveal. Never show a hidden HWND.
                 * No pointer, keyboard or other display receives input. */
                if (send_icon(WM_LBUTTONDBLCLK,MK_LBUTTON)) {
                    state|=TRAY_REQUEST;
                    send_icon(WM_LBUTTONUP,0);
                }
            }
        }
    }
    if (!same_target()) return state & TRAY_REQUEST;
    if (IsWindowVisible(best)) state|=VISIBLE;
    else state|=HIDDEN;
    if (IsIconic(best)) state|=MINIMIZED;
    if (GetForegroundWindow()==best) state|=FOREGROUND;
    if (count>1) state|=MULTIPLE;
    return state;
}
