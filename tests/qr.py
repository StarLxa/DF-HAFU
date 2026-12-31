"""Explicit live QR check. No account scan or credentials required. Temporary user only."""
import os, pathlib, socket, subprocess, tempfile, time, urllib.request, http.cookiejar, json, secrets
tmp_root=pathlib.Path(__file__).resolve().parents[1]/'.local'/'tmp'
tmp_root.mkdir(mode=0o700,parents=True,exist_ok=True)
with tempfile.TemporaryDirectory(dir=str(tmp_root),prefix="hafu-qr-") as tmp:
    with socket.socket() as s:
        s.bind(("127.0.0.1",0))
        port=s.getsockname()[1]
    base=f"http://127.0.0.1:{port}"
    env=dict(os.environ,HAFU_DIR=tmp,HAFU_PORT=str(port))
    env.pop("HAFU_OWNER",None)
    env.pop("HAFU_OFFLINE",None)
    client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    def call(op,data):
        req=urllib.request.Request(base+"/api/"+op,json.dumps(data).encode(),headers={"Origin":base,"Content-Type":"application/json","X-Hafu":"2"})
        with client.open(req,timeout=45) as resp:return json.load(resp)
    p=subprocess.Popen(["./target/debug/hafu-beta"],env=env)
    try:
        time.sleep(.45)
        assert p.poll() is None
        pw=secrets.token_urlsafe()
        call("register",dict(name="localtest",password=pw,repeat=pw,q1="first question",q2="second question",a1="first answer",a2="second answer"))
        qr=call("qr",{})
        assert qr["image"].startswith("data:image/") and len(qr["image"])>200
        print("PASS QR image")
        key=dict(sessionId=qr["sessionId"])
        assert call("poll",key)["waiting"]
        call("cancel",key)
        print("PASS QR waiting and cancel")
    finally:
        p.terminate()
        p.wait()
