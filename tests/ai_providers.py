"""Real settings and WinHTTP against a localhost stub, with generated test keys.
No user credentials, screenshots or remote requests. Pass the path to the test EXE.
"""
import asyncio, base64, http.server, io, json, os, secrets, subprocess, tempfile, threading
from pathlib import Path
from PIL import Image
from smoke import (u,gui,k,find,exe,owner_exe,wait,post,logical_click,edit_text,detail,LocalModel)

PRESETS = (
    ('deepseek','https://api.deepseek.com/chat/completions','deepseek-flash','chat'),
    ('opendesign','https://amr-link.open-design.ai/v1/responses','deepseek-v4.1-flash-1214','responses'),
    ('opencode','https://opencode.ai/inference/openai/v1/chat/completions','deepseek-v4.1-flash','chat'),
    ('opencode_go','https://opencode.ai/inference/go/openai/v1/chat/completions','deepseek-v4.1-flash','chat'),
    ('openai','https://api.openai.com/v1/responses','gpt-5.4-mini','responses'),
    ('anthropic','https://api.anthropic.com/v1/messages','claude-haiku-5-5','messages'),
)
class ModelStub(LocalModel):
    def do_POST(self):
        ctx=self.server
        try:
            assert self.path==ctx.route and self.headers['User-Agent'].startswith('HigloCapture/')
            req=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            assert req['model']=='local-probe'
            assert ctx.secret not in json.dumps(req)
            if self.path=='/v1/messages':
                assert self.headers['anthropic-version']=='2023-06-01'
                if ctx.bearer:
                    assert not self.headers['x-api-key']
                    assert self.headers['Authorization']=='Bearer '+ctx.secret
                else:
                    assert self.headers['x-api-key']==ctx.secret
                    assert not self.headers['Authorization']
                assert req['system'] and req['max_tokens']>0
                part,prompt=req['messages'][0]['content']
                assert part['source']['media_type']=='image/png'
                raw=part['source']['data']
            else:
                assert self.headers['Authorization']=='Bearer '+ctx.secret
                assert not self.headers['x-api-key'] and not self.headers['anthropic-version']
                if self.path=='/v1/responses':
                    assert req['store'] is False and req['instructions']
                    prompt,part=req['input'][0]['content']
                    assert prompt['type']=='input_text' and part['type']=='input_image'
                    url=part['image_url']
                else:
                    assert req['messages'][0]['role']=='system'
                    prompt,part=req['messages'][1]['content']
                    assert part['type']=='image_url'
                    url=part['image_url']['url']
                prefix,raw=url.split(',',1)
                assert prefix=='data:image/png;base64'
            assert prompt['text'].startswith('整张图') and not any(c in prompt['text'] for c in '红绿蓝黄')
            with Image.open(io.BytesIO(base64.b64decode(raw,validate=True))) as im:
                assert im.size==(128,128) and im.format=='PNG'
                colors=im.convert('RGB').getcolors(1)
                assert colors and len(colors)==1
                color={(255,0,0):'红色',(0,255,0):'绿色',(0,0,255):'蓝色',(255,255,0):'黄色'}[colors[0][1]]
            out={
                '/v1/chat/completions':{'choices':[{'message':{'content':color}}]},
                '/v1/responses':{'output':[{'type':'reasoning'},{'type':'message','content':[{'type':'output_text','text':color}]}]},
                '/v1/messages':{'content':[{'type':'thinking','thinking':'ignore'},{'type':'text','text':color}]}
            }[self.path]
            ctx.completed.append(self.path)
            self.reply(out)
        except Exception as err:
            ctx.failed.append(type(err).__name__)
            self.send_error(500)
            raise

async def check(tmp,server):
    assert not find('HigloCaptureSettings') and not find('HigloCapturePermission')
    sequence=u.GetClipboardSequenceNumber()
    env={**os.environ,'LOCALAPPDATA':tmp,'HIGLO_CAPTURE_API_KEY':'legacy-env-must-not-leak'}
    path=Path(tmp,'HigloCapture','vision.json')
    def state():
        try:return json.loads(path.read_text('utf8')) if path.exists() else {}
        except PermissionError:return {}
    def start():
        return subprocess.Popen([exe,'--ai-settings'],env=env)
    app=start()
    own=lambda cls:find(cls,app.pid)
    async def visible(cls):
        return await wait(lambda:(h:=own(cls)) and gui.IsWindowVisible(h) and h)
    async def panel():
        h=await visible('HigloCaptureSettings')
        assert owner_exe(h)==exe
        await asyncio.sleep(.19)
        return h,*(gui.GetDlgItem(h,i) for i in (201,202,203))
    async def click(x,y):
        assert own('HigloCaptureSettings')==h
        logical_click(h,x,y,956)
        await asyncio.sleep(.16)
    def put(control,value):
        assert gui.IsWindowVisible(control)
        gui.SendMessage(control,k.WM_SETTEXT,0,value)
    async def close():
        post(h,k.WM_CLOSE)
        await wait(lambda:app.poll() is not None)
        assert app.returncode==0
    issued=[]
    def token():
        v='higlo-capture-fixture-'+secrets.token_hex(16)
        issued.append(v)
        return v
    try:
        h,ep,model,key=await panel()
        assert gui.GetWindowLong(key,k.GWL_STYLE)&k.ES_PASSWORD
        await click(830,493)
        assert not path.exists()
        for i,(name,url,chosen,protocol) in enumerate(PRESETS):
            await click(326+i%4*168,178+i//4*47)
            assert not gui.IsWindowVisible(ep) and gui.IsWindowVisible(key)
            assert edit_text(model)==chosen and not edit_text(key)
            put(key,token())
            await click(830,493)
            await wait(lambda:state().get('active')==name)
            rec=state()['entries'][name]
            assert (rec['url'],rec['model'],rec['protocol'])==(url,chosen,protocol)
            assert len(rec['protected_key'])>40 and not edit_text(key)
            assert not any(x in path.read_text('utf8') for x in issued)
        assert len(state()['entries'])==6
        print('Six key-only presets saved to separate encrypted profiles, no raw keys',flush=True)
        await click(326,178)
        await click(830,493)
        await wait(lambda:state().get('active')=='deepseek')
        await close()
        app=start()
        h,ep,model,key=await panel()
        assert edit_text(model)=='deepseek-flash' and not edit_text(key)
        await click(326+168*2,225)
        assert not gui.IsWindowVisible(key) and edit_text(model)=='qwen2.5vl:3b'
        await click(830,225)
        assert gui.IsWindowVisible(ep) and gui.IsWindowVisible(key)
        origin=f'http://127.0.0.1:{server.server_port}'
        put(ep,origin+'/v1')
        put(model,'local-probe')
        server.completed=[];server.failed=[]
        print('Saved service restored on restart, no key shown, Ollama hides key input',flush=True)
        async def test_image(y,cancel=False):
            n=len(server.completed)
            await click(333,y)
            permission=await visible('HigloCapturePermission')
            details=detail(permission)
            assert origin+server.route in details and '128 × 128' in details
            assert 'local-probe' in details and not any(s in details for s in issued)
            if cancel:
                post(permission,k.WM_KEYDOWN,k.VK_RETURN) # default action is cancel
            else:
                logical_click(permission,462,374,564)
            await wait(lambda:not own('HigloCapturePermission'))
            await wait(lambda:gui.IsWindowEnabled(h))
            assert not server.failed
            assert len(server.completed)==n+(not cancel)
        for i,route in enumerate(['/v1/chat/completions','/v1/responses','/v1/messages','/v1/messages']):
            y=538 if i<2 else 583
            if i<3:await click(353+224*i,272)
            if i==3:await click(500,367)
            server.route=route;server.bearer=i==3
            # A saved key cannot follow a changed protocol or authentication method.
            if i:
                previous=path.read_bytes()
                await click(830,y)
                assert previous==path.read_bytes()
                assert not own('HigloCapturePermission')
            server.secret=token()
            put(key,server.secret)
            if not i:
                await test_image(y,True)
                assert state()['active']=='deepseek'
            await test_image(y)
            await click(830,y)
            await wait(lambda:state().get('active')=='custom' and state()['entries']['custom']['url']==origin+route)
            assert state()['entries']['custom']['claude_bearer']==server.bearer
            assert not any(s in path.read_text('utf8') for s in issued)
            assert not edit_text(key)
            await test_image(y)
        print('Default cancellation sent nothing. Eight WinHTTP requests verified locally with real PNG, auth, protocol and saved key',flush=True)
        await close()
        app=start()
        h,ep,model,key=await panel()
        assert edit_text(ep)==origin+'/v1/messages' and not edit_text(key)
        await test_image(583)
        before=state()
        await click(868,451)
        dialog=await visible('#32770')
        assert gui.GetWindowText(dialog)=='框个图 · 确认'
        gui.SendMessage(gui.GetDlgItem(dialog,k.IDYES),k.BM_CLICK,0,0)
        await wait(lambda:'protected_key' not in state()['entries']['custom'])
        assert all(before['entries'][n]==state()['entries'][n] for n,*_ in PRESETS)
        await click(326,178)
        await click(830,493)
        await wait(lambda:state()['active']=='deepseek')
        await click(867,360)
        dialog=await visible('#32770')
        assert gui.GetWindowText(dialog)=='框个图 · 确认'
        gui.SendMessage(gui.GetDlgItem(dialog,k.IDYES),k.BM_CLICK,0,0)
        await wait(lambda:state()['active'] is None)
        assert 'protected_key' not in state()['entries']['deepseek']
        assert state()['entries']['openai']==before['entries']['openai']
        await close()
        assert sequence==u.GetClipboardSequenceNumber()
        print('Reopened Claude gateway reused its key. Confirmed removals left other keys intact. Clipboard unchanged.',flush=True)
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=5)

if __name__=='__main__':
    with tempfile.TemporaryDirectory() as tmp, http.server.HTTPServer(('127.0.0.1',0),ModelStub) as server:
        threading.Thread(target=server.serve_forever,daemon=True).start()
        try:asyncio.run(check(tmp,server))
        finally:server.shutdown()
