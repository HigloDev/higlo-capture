"""Exercise PNG, JPEG and WebP saves on an isolated synthetic white panel."""
import asyncio, ctypes, subprocess, tempfile, os, json
from pathlib import Path
from smoke import u,gui,k,proc,find,opened,wait,post,xy,drag,Image,exe

async def main(ext,profile):
    base=Path(profile,'HigloCapture')
    base.mkdir(exist_ok=True)
    (base/'preferences.json').write_text(json.dumps({'format':['png','jpg','webp'].index(ext),'quality':95}),'utf8')
    assert not opened()
    assert u.GetSystemMetrics(0)>=930 and u.GetSystemMetrics(1)>=590
    panel=gui.CreateWindowEx(k.WS_EX_TOPMOST|k.WS_EX_TOOLWINDOW|0x08000000,"STATIC","",k.WS_POPUP|k.WS_VISIBLE|6|0x100,100,100,800,400,0,0,0,None)
    try:
        gui.UpdateWindow(panel)
        # The previous Save dialog can still cover part of the next test panel.
        points=[(x,y) for x in (125,391,865) for y in (125,275,469)]
        def visible():
            return all(gui.WindowFromPoint(pt)==panel for pt in points)
        await wait(visible)
        await asyncio.sleep(.25)
        await wait(visible)
        app=subprocess.Popen([exe,"--snip"],env={**os.environ,"LOCALAPPDATA":profile})
    except BaseException:
        gui.DestroyWindow(panel)
        raise
    def own_dialog():
        found=[]
        def visit(h,_):
            if proc.GetWindowThreadProcessId(h)[1]==app.pid and gui.GetClassName(h)=="#32770" and gui.IsWindowVisible(h):found.append(h)
            return True
        gui.EnumWindows(visit,None)
        return found[0] if found else None
    try:
        h=await wait(lambda:opened(app.pid))
        await asyncio.sleep(.12)
        ox,oy,*_=gui.GetWindowRect(h)
        drag(h,125-ox,125-oy,865-ox,469-oy)
        scale=min(u.GetDpiForWindow(h)/96,(u.GetSystemMetrics(0)-12)/728)
        first=max(round(5*scale),866-round(724*scale))+round(25*scale)-ox
        y=470+round(37*scale)-oy
        await asyncio.sleep(.18)
        def click_at(x):
            post(h,k.WM_LBUTTONDOWN,1,xy(x,y))
            post(h,k.WM_LBUTTONUP,0,xy(x,y))
        click_at(first)
        await asyncio.sleep(.18)
        drag(h,225-ox,205-oy,590-ox,351-oy)
        await asyncio.sleep(.18)
        click_at(first+round((40*14+33)*scale))
        dlg=await wait(own_dialog,12)
        await asyncio.sleep(.35)
        edits=[]
        def visit(child,_):
            if gui.GetClassName(child)=="Edit" and gui.IsWindowVisible(child):edits.append(child)
            return True
        gui.EnumChildWindows(dlg,visit,None)
        def filename(edit):
            buf=ctypes.create_unicode_buffer(2048)
            gui.SendMessage(edit,k.WM_GETTEXT,len(buf),ctypes.addressof(buf))
            return buf.value
        edit=next((e for e in edits if gui.GetDlgCtrlID(e)==1001 and filename(e).startswith("框个图_")),None)
        assert edit,[(gui.GetDlgCtrlID(e),len(gui.GetWindowText(e))) for e in edits]
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/('测试标注.'+ext)
            gui.SendMessage(edit,k.WM_SETTEXT,0,str(path))
            assert filename(edit)==str(path)
            post(dlg,k.WM_COMMAND,k.IDOK,gui.GetDlgItem(dlg,k.IDOK))
            await wait(lambda:path.exists() and app.poll() is not None,12)
            assert app.returncode==0
            img=Image.open(path)
            assert img.size==(741,345),img.size
            assert img.format=={'png':'PNG','jpg':'JPEG','webp':'WEBP'}[ext],img.format
            red=img.getpixel((150,80))[:3]
            if ext=='jpg':assert red[0]>185 and red[0]-red[1]>75,red
            else:assert red==(255,81,75),red
            assert img.getpixel((10,10))[:3]==(255,255,255)
            assert img.getpixel((350,150))[:3]==(255,255,255)
            print("Native save dialog, Unicode filename, rectangle and clean crop OK",ext,img.size)
    finally:
        if app.poll() is None:
            if dlg:=own_dialog():post(dlg,k.WM_CLOSE)
            if win:=find("HigloCaptureOverlay",app.pid):post(win,k.WM_CLOSE)
            try:app.wait(timeout=2)
            except subprocess.TimeoutExpired:app.terminate()
        gui.DestroyWindow(panel)

if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        for ext in ['png','jpg','webp']:asyncio.run(main(ext,tmp))
