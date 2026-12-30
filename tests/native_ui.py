"""Exercise the real Windows panels in a temporary profile with a synthetic image.
Pass a candidate EXE, without any other HigloCapture resident. Never touch shell toggles.
"""
import asyncio
import ctypes
import json
import os
import subprocess
import tempfile
from pathlib import Path
from smoke import (u,gui,k,proc,find,opened,wait,post,xy,drag,exe,logical_click,
                   edit_text,owner_exe)

async def exercise(tmp):
    assert not find('HigloCaptureResident') and not opened() and not find('HigloCaptureSettings')
    seq=u.GetClipboardSequenceNumber()
    prefs=Path(tmp,'HigloCapture','preferences.json')
    vision=prefs.with_name('vision.json')
    # Exercise the real change and restore paths while Alt+A may belong to another app.
    primary='Alt+A'
    if u.RegisterHotKey(None,812,k.MOD_ALT,ord('A')):
        u.UnregisterHotKey(None,812)
    else:
        for fn in [8,7,6,10,4]:
            if u.RegisterHotKey(None,812,0,k.VK_F1+fn-1):
                u.UnregisterHotKey(None,812)
                primary=f'F{fn}'
                break
        assert primary!='Alt+A', 'No free test hotkey'
        prefs.parent.mkdir()
        prefs.write_text(json.dumps({'keys':[primary,'F3','L','T']}),'utf8')
    def get():
        return json.loads(prefs.read_text('utf8')) if prefs.is_file() else {}
    env={**os.environ,'LOCALAPPDATA':tmp,'HIGLO_CAPTURE_API_KEY':''}
    app=subprocess.Popen([exe],env=env)
    own=lambda cls:find(cls,app.pid)
    visible=lambda cls:(h:=own(cls)) and gui.IsWindowVisible(h) and h
    panel=None
    try:
        tray=await wait(lambda:own('HigloCaptureResident'))
        assert owner_exe(tray)==exe
        await wait(lambda:gui.GetWindowText(tray).endswith(primary))
        assert gui.GetWindowText(tray).startswith('框个图 · ')
        print("Tray test hotkey",primary,flush=True)
        post(tray,k.WM_APP+52,1,k.WM_RBUTTONUP)
        popup=await wait(lambda:visible("HigloCaptureTrayMenu"))
        logical_click(popup,90,350,308)
        h=await wait(lambda:visible('HigloCaptureSettings'))
        await asyncio.sleep(.3)
        assert gui.GetWindowText(h)=='框个图 · 设置'
        print('Tray -> native preferences',gui.GetClientRect(h),flush=True)
        def click(x,y):
            assert own('HigloCaptureSettings')==h
            logical_click(h,x,y,956)
        async def page(n):
            click(84,94+n*48)
            await asyncio.sleep(.18)
        await page(2)
        click(537,203)
        await wait(lambda:get().get('theme')==1)
        await asyncio.sleep(.18)
        click(777,503)
        await wait(lambda:get().get('size')==18)
        click(864,297)
        await asyncio.sleep(.15)
        post(h,k.WM_KEYDOWN,k.VK_END)
        await asyncio.sleep(.15)
        print("Dark mode and UI font size persisted, annotation page scrolled",flush=True)
        await page(3)
        click(801,193)
        await asyncio.sleep(.18)
        # F9 only belongs to this temporary test instance. Never seize a busy key.
        if u.RegisterHotKey(None,813,0,k.VK_F9):
            try:
                post(h,k.WM_KEYDOWN,k.VK_F9)
                await asyncio.sleep(.3)
                assert get()['keys'][0]==primary
            finally:u.UnregisterHotKey(None,813)
            post(h,k.WM_KEYDOWN,k.VK_F9)
            await wait(lambda:get()['keys'][0]=='F9' and gui.GetWindowText(tray).endswith('F9'))
            if primary=='Alt+A':
                click(805,95)
            else:
                click(801,193)
                await asyncio.sleep(.15)
                post(h,k.WM_KEYDOWN,k.VK_F1+int(primary[1:])-1)
            await wait(lambda:get()['keys'][0]==primary and gui.GetWindowText(tray).endswith(primary))
            print(f'Busy F9 kept {primary}, live F9 rebind and {primary} restore passed',flush=True)
        else:
            post(h,k.WM_KEYDOWN,k.VK_ESCAPE)
        await page(4)
        prefix=gui.GetDlgItem(h,200)
        assert gui.IsWindowVisible(prefix)
        gui.SendMessage(prefix,k.WM_SETTEXT,0,'试用图片')
        await wait(lambda:get().get('prefix')=='试用图片')
        gui.SendMessage(prefix,k.WM_SETTEXT,0,'bad?/file')
        await asyncio.sleep(.22)
        assert get()['prefix']=='试用图片'
        await page(6)
        click(831,224)  # Custom
        await asyncio.sleep(.18)
        ep=gui.GetDlgItem(h,201);model=gui.GetDlgItem(h,202)
        assert gui.IsWindowVisible(ep) and gui.IsWindowVisible(model)
        gui.SendMessage(model,k.WM_SETTEXT,0,'local-only-ui')
        gui.SendMessage(ep,k.WM_SETTEXT,0,'http://example.invalid/unsafe')
        await asyncio.sleep(.2)
        click(816,538)
        await asyncio.sleep(.2)
        assert not vision.exists()
        gui.SendMessage(ep,k.WM_SETTEXT,0,'http://127.0.0.1:11434/v1/chat/completions')
        await asyncio.sleep(.1)
        click(816,538)
        await wait(vision.exists)
        assert json.loads(vision.read_text())['entries']['custom']['model']=='local-only-ui'
        print('Filename validation, endpoint validation and local configuration saved in test profile',flush=True)
        for n in [0,1,5,7,8]:await page(n)
        post(h,k.WM_CLOSE)
        await wait(lambda:not own('HigloCaptureSettings'))
        post(tray,k.WM_APP+57,5)
        h=await wait(lambda:visible('HigloCaptureSettings'))
        await asyncio.sleep(.25)
        await page(4)
        assert edit_text(gui.GetDlgItem(h,200))=='试用图片'
        post(h,k.WM_CLOSE)
        await wait(lambda:not own('HigloCaptureSettings'))
        print("Nine settings pages and persistence after reopening passed",flush=True)
        # Only the test window's interior is analysed. No image is copied or submitted.
        panel=gui.CreateWindowEx(k.WS_EX_TOPMOST|k.WS_EX_TOOLWINDOW|0x08000000,'STATIC','',k.WS_POPUP|k.WS_VISIBLE|6|0x100,100,100,790,360,0,0,0,None)
        gui.UpdateWindow(panel)
        dc=gui.GetDC(panel)
        brush=gui.CreateSolidBrush(0xffffff);gui.FillRect(dc,(0,0,790,360),brush);gui.DeleteObject(brush)
        font=gui.LOGFONT();font.lfHeight=-42;font.lfFaceName='Microsoft YaHei UI'
        obj=gui.CreateFontIndirect(font);old=gui.SelectObject(dc,obj)
        gui.SetTextColor(dc,0x111111);gui.SetBkMode(dc,k.TRANSPARENT)
        gui.DrawText(dc,'框个图  文字识别',-1,(60,40,755,140),k.DT_LEFT)
        gui.DrawText(dc,'示例号码 13800138000',-1,(60,155,755,260),k.DT_LEFT)
        gui.SelectObject(dc,old);gui.DeleteObject(obj);gui.ReleaseDC(panel,dc)
        await asyncio.sleep(.2)
        assert all(gui.WindowFromPoint(a)==panel for a in [(120,120),(850,400),(400,250)])
        post(tray,k.WM_APP+53)
        overlay=await wait(lambda:opened(app.pid))
        ox,oy,*_=gui.GetWindowRect(overlay)
        drag(overlay,121-ox,121-oy,850-ox,400-oy)
        await asyncio.sleep(.15)
        post(overlay,k.WM_KEYDOWN,ord('T'))
        insight=await wait(lambda:visible('HigloCaptureInsight'))
        await wait(lambda:gui.IsWindowVisible(gui.GetDlgItem(insight,251)))
        def result():return edit_text(gui.GetDlgItem(insight,251))
        assert "文字识别" in result() and "13800138000" in result().replace(" ","")
        logical_click(insight,339,637,1000)
        await wait(lambda:"文字识别" in result() and "13800138000" not in result().replace(" ",""))
        for x in [692,796,934,547]:
            logical_click(insight,x,77,1000)
            await asyncio.sleep(.22)
        await wait(lambda:gui.IsWindowVisible(gui.GetDlgItem(insight,251)))
        assert '13800138000' not in result().replace(' ','')
        post(insight,k.WM_KEYDOWN,k.VK_ESCAPE)
        await wait(lambda:opened(app.pid))
        post(overlay,k.WM_KEYDOWN,k.VK_F3)
        pin=await wait(lambda:visible('HigloCapturePin'))
        tools=await wait(lambda:visible('HigloCapturePinTools'))
        await asyncio.sleep(.12)
        first=gui.GetWindowRect(pin)
        logical_click(tools,181,24,558)
        await wait(lambda:gui.GetWindowRect(pin)!=first)
        logical_click(tools,278,24,558)
        await asyncio.sleep(.15)
        logical_click(tools,530,25,558)
        await wait(lambda:not own('HigloCapturePin'))
        print('Native OCR edit, real redaction, tabs and pin zoom/opacity/close passed',flush=True)
        assert seq==u.GetClipboardSequenceNumber()
        print('Clipboard sequence unchanged',flush=True)
    finally:
        for cls in ['HigloCaptureInsight','HigloCaptureSettings','HigloCapturePin','HigloCaptureOverlay','HigloCaptureTrayMenu','HigloCaptureResident']:
            if w:=own(cls):post(w,k.WM_CLOSE)
        if panel:gui.DestroyWindow(panel)
        try:app.wait(timeout=4)
        except subprocess.TimeoutExpired:app.terminate()
        assert app.returncode==0,app.returncode
if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:asyncio.run(exercise(tmp))
