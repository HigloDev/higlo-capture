"""Windows interactive smoke test. Use an unlocked test session without another HigloCapture.
Only the test panel is requested via MCP. No global keystrokes or clipboard writes.
Requires pywin32, Pillow, psutil and the Python MCP SDK.
"""
import asyncio, ctypes as c, json, subprocess, sys, time, base64, io
import tempfile, threading, http.server, os, secrets
from pathlib import Path
u=c.WinDLL("user32",use_last_error=True)
u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
import win32gui as gui, win32con as k, win32process as proc, psutil
from PIL import Image
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

exe=Path(sys.argv[1]).resolve()
def find(cls,pid=None):
    h=gui.FindWindow(cls,None)
    if h and (pid is None or proc.GetWindowThreadProcessId(h)[1]==pid):return h
    return 0
def xy(x,y): return x|(y<<16)
def post(h,m,w=0,l=0):gui.PostMessage(h,m,w,l)
async def wait(fn,limit=9):
    end=time.monotonic()+limit
    while time.monotonic()<end:
        if value:=fn():return value
        await asyncio.sleep(.025)
    raise RuntimeError("Timeout at "+str(fn))
def opened(pid=None):
    h=find('HigloCaptureOverlay',pid)
    return h if h and gui.IsWindowVisible(h) else 0
def drag(h,x,y,x1,y1):
    post(h,k.WM_LBUTTONDOWN,1,xy(x,y))
    post(h,k.WM_MOUSEMOVE,1,xy(x1,y1))
    post(h,k.WM_LBUTTONUP,0,xy(x1,y1))
def click(h,x,y):
    post(h,k.WM_LBUTTONDOWN,1,xy(x,y))
    post(h,k.WM_LBUTTONUP,0,xy(x,y))
def logical_click(h,x,y,width):
    _,_,w,_=gui.GetClientRect(h)
    scale=w/width
    click(h,round(x*scale),round(y*scale))
def edit_text(h):
    buf=c.create_unicode_buffer(32768)
    gui.SendMessage(h,k.WM_GETTEXT,len(buf),c.addressof(buf))
    return buf.value
def detail(h):
    assert owner_exe(h)==exe and gui.GetClassName(h)=="HigloCapturePermission"
    assert gui.GetWindowText(h)=="框个图 · 确认"
    return edit_text(gui.GetDlgItem(h,217))
def owner_exe(h):
    return Path(psutil.Process(proc.GetWindowThreadProcessId(h)[1]).exe()).resolve()

class LocalModel(http.server.BaseHTTPRequestHandler):
    """The two WinHTTP suites share one loopback-only JSON responder."""
    def log_message(self,*args): pass

    def reply(self, message):
        assert self.client_address[0] == "127.0.0.1"
        data = json.dumps(message, ensure_ascii=False).encode("utf-8")
        headers = {
            "Content-Type": "application/json; charset=utf-8",
            "Cache-Control": "no-store",
            "Content-Length": str(len(data)),
        }
        self.send_response(200)
        for key, value in headers.items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(data)

class VisionStub(LocalModel):
    def do_POST(self):
        assert self.path=="/v1/chat/completions"
        if self.server.test_key is None:assert not self.headers['Authorization']
        else:assert self.headers['Authorization']=='Bearer '+self.server.test_key
        content=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert content["model"]=="fixture-only"
        prompt,part=content["messages"][-1]["content"]
        assert prompt["text"]=="测试标记的颜色"
        picture=Image.open(io.BytesIO(base64.b64decode(part["image_url"]["url"].split(",")[1])))
        assert picture.size==(672,242)
        rgb=picture.getpixel((10,55))[:3]
        self.reply({"choices":[{"message":{"content":f"local stub RGB {rgb}"}}]})

async def tray(temp):
    env={**os.environ,"LOCALAPPDATA":temp,"HIGLO_CAPTURE_API_KEY":""}
    assert not find("HigloCaptureResident") and not opened()
    app=subprocess.Popen([exe],env=env)
    try:
        h=await wait(lambda:find("HigloCaptureResident",app.pid))
        await asyncio.sleep(.5)
        title=gui.GetWindowText(h)
        p=psutil.Process(app.pid)
        start=p.cpu_times();await asyncio.sleep(5);end=p.cpu_times()
        mem=p.memory_info()
        print("resident",title, "rss",mem.rss,"private",mem.private,"cpu_5s",round(end.user+end.system-start.user-start.system,4),flush=True)
        if title.endswith("Alt+A"):
            ok=u.RegisterHotKey(None,801,k.MOD_ALT,ord("A"))
            if ok:u.UnregisterHotKey(None,801)
            assert not ok and c.get_last_error()==1409,(ok,c.get_last_error())
            print("Alt+A registered by resident",flush=True)
        else:
            assert '占用' in title
            print('Alt+A already in use. Tray remains usable.',flush=True)
            post(h,k.WM_HOTKEY,1,xy(k.MOD_ALT,ord("A")))
            await asyncio.sleep(.16)
            assert not opened(app.pid)
        for _ in range(4):
            t=time.monotonic()
            if title.endswith("Alt+A"):
                post(h,k.WM_HOTKEY,1,xy(k.MOD_ALT,ord("A")))
            else:
                post(h,k.WM_APP+53)
            overlay=await wait(lambda:opened(app.pid))
            assert owner_exe(overlay)==exe
            print("WM_HOTKEY to visible ms" if title.endswith("Alt+A") else "Tray request to visible ms",round(1000*(time.monotonic()-t)),gui.GetWindowRect(overlay),u.GetDpiForWindow(overlay),flush=True)
            post(overlay,k.WM_KEYDOWN,k.VK_ESCAPE)
            await wait(lambda:not find("HigloCaptureOverlay"))
            assert app.poll() is None
            await asyncio.sleep(.2)
        print("Esc returned to tray, rss",p.memory_info().rss,"private",p.memory_info().private,flush=True)
    finally:
        if (h:=find("HigloCaptureResident",app.pid)):post(h,k.WM_CLOSE)
        try:app.wait(timeout=3)
        except subprocess.TimeoutExpired:app.terminate()
        assert app.returncode==0,app.returncode
    if title.endswith("Alt+A"):
        assert u.RegisterHotKey(None,801,k.MOD_ALT,ord("A"))
        try:
            force=subprocess.Popen([exe],env=env)
            try:
                hwnd=await wait(lambda:find("HigloCaptureResident",force.pid))
                await asyncio.sleep(.35)
                assert "占用" in gui.GetWindowText(hwnd)
                print("busy hotkey: app stayed in tray",flush=True)
            finally:
                if (h:=find("HigloCaptureResident",force.pid)):post(h,k.WM_CLOSE)
                force.wait(timeout=3)
        finally:u.UnregisterHotKey(None,801)

async def migrate_test_profile(temp,url,server):
    assert not find('HigloCaptureSettings')
    app=subprocess.Popen([exe,'--ai-settings'],env={**os.environ,'LOCALAPPDATA':temp,'HIGLO_CAPTURE_API_KEY':''})
    try:
        h=await wait(lambda:find('HigloCaptureSettings',app.pid))
        await wait(lambda:gui.IsWindowVisible(h))
        await asyncio.sleep(.2)
        assert edit_text(gui.GetDlgItem(h,201))==url
        assert edit_text(gui.GetDlgItem(h,202))=='fixture-only'
        server.test_key='fixture-'+secrets.token_hex(18)
        key=gui.GetDlgItem(h,203)
        assert gui.IsWindowVisible(key)
        gui.SendMessage(key,k.WM_SETTEXT,0,server.test_key)
        logical_click(h,833,538,956)
        file=Path(temp,'HigloCapture','vision.json')
        def migrated():
            try:return json.loads(file.read_text('utf8')).get('active')=='custom'
            except PermissionError:return False  # Windows atomic file replacement
        await wait(migrated)
        assert server.test_key not in file.read_text('utf8')
        post(h,k.WM_CLOSE)
        await wait(lambda:app.poll() is not None)
        assert app.returncode==0
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=4)

async def sdk(temp,url,server):
    params=StdioServerParameters(command=str(exe),args=["--mcp"],env={"LOCALAPPDATA":temp,"HIGLO_CAPTURE_API_KEY":""})
    async with stdio_client(params) as (rd,wr):
        async with ClientSession(rd,wr) as s:
            init=await s.initialize()
            assert init.serverInfo.name=="higlo-capture" and init.serverInfo.title=="框个图"
            avail=[t.name for t in (await s.list_tools()).tools]
            assert len(avail)==6
            print("MCP",init.protocolVersion,avail,flush=True)
            info=json.loads((await s.call_tool("screen_info",{})).content[0].text)
            print(info,flush=True)
            x,y=100,100
            W,H=720,290
            # A topmost, opaque, plain Win32 fixture. All requested pixels are inside this window.
            panel=gui.CreateWindowEx(k.WS_EX_TOPMOST|k.WS_EX_TOOLWINDOW|0x08000000,"STATIC","",k.WS_POPUP|k.WS_VISIBLE|6|0x100,x,y,W,H,0,0,0,None)
            try:
                gui.UpdateWindow(panel)
                await asyncio.sleep(.16)
                def paint(qr=False):
                    dc=gui.GetDC(panel)
                    brush=gui.CreateSolidBrush(0xffffff)
                    gui.FillRect(dc,(0,0,W,H),brush)
                    gui.DeleteObject(brush)
                    brush=gui.CreateSolidBrush(0x448c12)
                    gui.FillRect(dc,(28,42,60,248),brush)
                    gui.DeleteObject(brush)
                    font=gui.LOGFONT();font.lfHeight=-48;font.lfFaceName="Microsoft YaHei UI"
                    key=gui.CreateFontIndirect(font)
                    prev=gui.SelectObject(dc,key)
                    gui.SetTextColor(dc,0x161616);gui.SetBkMode(dc,k.TRANSPARENT)
                    gui.DrawText(dc,"框个图  文字识别",-1,(94,59,680,204),k.DT_LEFT)
                    if qr:
                        brush=gui.CreateSolidBrush(0xffffff)
                        gui.FillRect(dc,(0,0,W,H),brush)
                        gui.DeleteObject(brush)
                        brush=gui.CreateSolidBrush(0)
                        for row,bits in enumerate(Path(__file__).with_name("qr.txt").read_text().splitlines()):
                            for col,bit in enumerate(bits):
                                if bit=="1":
                                    xx=240+col*6
                                    yy=66+row*6
                                    gui.FillRect(dc,(xx,yy,xx+6,yy+6),brush)
                        gui.DeleteObject(brush)
                    gui.SelectObject(dc,prev);gui.DeleteObject(key)
                    gui.ReleaseDC(panel,dc)
                def page(shift):
                    dc=gui.GetDC(panel)
                    for yy in range(0,H,2):
                        value=(((yy+shift)*15485863+13)*17239)&0xffffff
                        brush=gui.CreateSolidBrush(value)
                        gui.FillRect(dc,(0,yy,W,yy+2),brush)
                        gui.DeleteObject(brush)
                    gui.ReleaseDC(panel,dc)
                async def call(name,mode):
                    if mode=="scroll":page(0)
                    else:paint(mode=="qr")
                    await asyncio.sleep(.12)
                    assert all(gui.WindowFromPoint((x+i,y+j))==panel for i,j in [(25,25),(695,265),(390,108)])
                    job=asyncio.create_task(s.call_tool(name,{"question":"测试标记的颜色"} if mode=="vision" else {}))
                    h=await wait(opened)
                    assert owner_exe(h)==exe
                    pid=proc.GetWindowThreadProcessId(h)[1]
                    try:
                        await asyncio.sleep(.08)
                        if mode=="cancel":
                            post(h,k.WM_KEYDOWN,k.VK_ESCAPE)
                        else:
                            ox,oy,*_=gui.GetWindowRect(h)
                            drag(h,x+24-ox,y+24-oy,x+695-ox,y+265-oy)
                            if mode=="annotation":
                                await asyncio.sleep(.12)
                                scale=min(u.GetDpiForWindow(h)/96,(u.GetSystemMetrics(0)-12)/728)
                                bx=max(round(5*scale),x+696-round(724*scale))-ox
                                by=y+266+round(12*scale)-oy
                                tx=bx+round(265*scale)
                                click(h,tx,by+round(25*scale))
                                await asyncio.sleep(.15)
                                pos=(x+431-ox,y+156-oy)
                                click(h,*pos)
                                edit=await wait(lambda:gui.FindWindowEx(h,0,'Edit',None))
                                gui.SendMessage(edit,k.WM_SETTEXT,0,"测试标注")
                                # Change the swatch while editing. The field must keep the text.
                                click(h,tx+round(119*scale),by+round(127*scale))
                                await asyncio.sleep(.22)
                                assert gui.IsWindow(edit) and edit_text(edit)=="测试标注"
                                post(edit,k.WM_KEYDOWN,k.VK_RETURN)
                                await wait(lambda:not gui.IsWindow(edit))
                                post(h,k.WM_LBUTTONDBLCLK,1,xy(pos[0]+7,pos[1]+12))
                                edit=await wait(lambda:gui.FindWindowEx(h,0,'Edit',None))
                                gui.SendMessage(edit,k.WM_SETTEXT,0,"取消的内容")
                                post(edit,k.WM_KEYDOWN,k.VK_ESCAPE)
                                await wait(lambda:not gui.IsWindow(edit))
                            if mode=="pin":
                                post(h,k.WM_KEYDOWN,k.VK_F3)
                                pin=await wait(lambda:find('HigloCapturePin'))
                                assert owner_exe(pin)==exe
                                await wait(lambda:gui.IsWindowVisible(pin))
                                post(pin,k.WM_KEYDOWN,k.VK_ESCAPE)
                                await wait(lambda:opened())
                            if mode=="scroll":
                                post(h,k.WM_KEYDOWN,ord("L"))
                                await wait(lambda:gui.WindowFromPoint((x+75,y+80))==panel)
                                await asyncio.sleep(.42)
                                for dy in [60,120]:
                                    page(dy)
                                    await asyncio.sleep(.5)
                            post(h,k.WM_KEYDOWN,k.VK_RETURN)
                            if mode=="vision":
                                dlg=await wait(lambda:find("HigloCapturePermission",pid))
                                await wait(lambda:gui.IsWindowVisible(dlg))
                                info=detail(dlg)
                                assert url in info and "fixture-only" in info and "测试标记的颜色" in info
                                logical_click(dlg,458,370,564)
                        return await asyncio.wait_for(job,10)
                    finally:
                        if gui.IsWindow(h):post(h,k.WM_CLOSE)
                async def region(allow):
                    paint()
                    await asyncio.sleep(.15)
                    assert not find('HigloCapturePermission')
                    assert all(gui.WindowFromPoint(pt)==panel for pt in [(145,145),(279,248),(220,216)])
                    task=asyncio.create_task(s.call_tool('capture_region',dict(x=140,y=140,width=150,height=120)))
                    dlg=await wait(lambda:find('HigloCapturePermission'))
                    await wait(lambda:gui.IsWindowVisible(dlg))
                    content=detail(dlg)
                    assert '(140, 140)' in content and '150 px' in content and '120 px' in content
                    if allow:logical_click(dlg,455,370,564)
                    else:post(dlg,k.WM_KEYDOWN,k.VK_RETURN)
                    return await asyncio.wait_for(task,10)
                refused=await region(False)
                assert refused.isError
                accepted=await region(True)
                assert not accepted.isError
                img=Image.open(io.BytesIO(base64.b64decode(accepted.content[0].data)))
                assert img.size==(150,120) and img.getpixel((5,50))[:3]==(18,140,68)
                print("MCP region default refusal and explicit synthetic-panel approval OK",flush=True)
                result=await call('capture_selection','ok')
                assert not result.isError and result.content[0].mimeType=="image/png"
                img=Image.open(io.BytesIO(base64.b64decode(result.content[0].data)))
                assert img.size==(672,242),img.size
                assert img.getpixel((10,55))[:3]==(18,140,68),img.getpixel((10,55))
                print("MCP interactive PNG dimensions and color OK",img.size,flush=True)
                result=await call('capture_selection','annotation')
                img=Image.open(io.BytesIO(base64.b64decode(result.content[0].data))).convert("RGB")
                assert img.size==(672,242)
                assert sum(count for count,p in img.crop((406,130,600,188)).getcolors(65536) if p[2]>200 and p[0]<100 and p[1]>105)>60
                print("Changing the annotation colour during input and cancelling a re-edit preserved blue text in the MCP crop",flush=True)
                result=await call('ocr_selection','ok')
                assert not result.isError and '文字识别' in result.content[0].text, 'local OCR failed'
                print("MCP interactive Chinese OCR OK",flush=True)
                result=await call('qr_selection','qr')
                assert not result.isError and result.content[0].text=="HigloCapture-OK"
                print("MCP QR OK",flush=True)
                result=await call('analyze_selection','vision')
                assert not result.isError and result.content[0].text=="local stub RGB (18, 140, 68)"
                print("MCP vision question and confirmed test-panel POST to local stub OK",flush=True)
                await migrate_test_profile(temp,url,server)
                data=(await s.call_tool('screen_info',{})).content[0].text
                assert server.test_key not in data and json.loads(data)['vision_configured']
                result=await call('analyze_selection','vision')
                assert not result.isError and result.content[0].text=="local stub RGB (18, 140, 68)"
                print('Live MCP picked up an encrypted settings key after legacy profile migration without restart',flush=True)
                result=await call('capture_selection','cancel')
                assert result.isError
                print("MCP cancellation OK",flush=True)
                result=await call('capture_selection','pin')
                assert not result.isError and result.content[0].mimeType=="image/png"
                print("Pin opened and dismissed OK",flush=True)
                result=await call('capture_selection','scroll')
                assert not result.isError
                img=Image.open(io.BytesIO(base64.b64decode(result.content[0].data)))
                assert img.size==(672,362),img.size
                print("Live scrolling window, 3 frames, height 242 + 60 + 60 OK",flush=True)
            finally:gui.DestroyWindow(panel)
async def main():
    seq=u.GetClipboardSequenceNumber()
    with tempfile.TemporaryDirectory() as profile:
        await tray(profile)
    with tempfile.TemporaryDirectory() as temp, http.server.HTTPServer(("127.0.0.1",0),VisionStub) as server:
        url="http://127.0.0.1:%s/v1/chat/completions"%server.server_port
        config=Path(temp)/"HigloCapture"/"vision.json"
        config.parent.mkdir()
        config.write_text(json.dumps({"url":url,"model":"fixture-only"}))
        threading.Thread(target=server.serve_forever,daemon=True).start()
        server.test_key=None
        try:await sdk(temp,url,server)
        finally:server.shutdown()
    assert seq==u.GetClipboardSequenceNumber()
    print("Clipboard sequence unchanged")
if __name__=="__main__":asyncio.run(asyncio.wait_for(main(),90))
