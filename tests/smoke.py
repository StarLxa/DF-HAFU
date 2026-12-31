"""Black-box Beta 2 suite. Creates only isolated, disposable accounts."""
import os,pathlib,socket,json,sqlite3,subprocess,tempfile,time,urllib.request,urllib.error,http.cookiejar,concurrent.futures,datetime,hashlib,base64
root=pathlib.Path(__file__).resolve().parents[1]
def run(folder):
    f=pathlib.Path(folder);db=f/'hafu-v2.sqlite3'
    with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
    base=f'http://127.0.0.1:{port}'
    env=dict(os.environ,HAFU_PORT=str(port),HAFU_DIR=folder,HAFU_OFFLINE='1')
    env.pop("HAFU_OWNER",None)
    def start():
        p=subprocess.Popen([root/'target/debug/hafu-beta'],env=env,cwd=root)
        for _ in range(80):
            try:urllib.request.urlopen(base).close();return p
            except OSError:time.sleep(.05)
        p.terminate();raise RuntimeError('no listener')
    def session():
        client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        def call(op,expected=200,**data):
            req=urllib.request.Request(base+'/api/'+op,json.dumps(data).encode(),headers={'X-Hafu':'2','Content-Type':'application/json','Origin':base})
            try:res=client.open(req,timeout=25)
            except urllib.error.HTTPError as e:res=e
            body=json.load(res);assert res.status==expected,(op,expected,res.status,body.get('error') if isinstance(body,dict) else '?')
            return body
        return call
    def sql(q,args=()):
        with sqlite3.connect(db) as c:return c.execute(q,args).fetchall()
    p=start()
    try:
        urllib.request.urlopen(urllib.request.Request(base+'/u/private-example?token=secret-query',
            headers={'Authorization':'Bearer secret-key','Cookie':'hafu=private-cookie'})).close()
        a,b,public=session(),session(),session()
        creds=dict(password='protected-test',repeat='protected-test',q1='first pet',q2='second pet',a1='orange',a2='cat')
        assert a('register',name='Alpha',**creds)['uid']==10001
        assert b('register',name='beta',**creds)['uid']==10002
        c=session()
        assert c('register',name='gamma',**creds)['uid']==10003
        def race(user):
            try:user('settings',**dict(user('me')['settings'],alias1='shared'));return True
            except AssertionError as ex:
                assert '422' in str(ex)
                return False
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            assert sum(pool.map(race,[b,c]))==1
        assert sql("select count(*) from names where name='shared'")==[(1,)]
        assert len(a('admin')['users'])==3;b('admin',403);public('admin',401)
        public('view',403,name='alpha')
        assert a('me')['renewal']['interval']==60
        public('auth-refresh',422)
        a('manage',422,action='config',interval=1,signup=True)
        a('manage',action='config',interval=45,signup=True)
        assert a('admin')['renewal']['interval']==45
        a('manage',action='config',notice='公告',signup=True)
        a('manage',action='map',code='3931',label='Test',special=False)
        assert any(i[0]=='3931' and i[2] for i in a('me')['maps'])
        def prefs(user,**overrides):
            s=user('me')['settings'];s.update(overrides);return s
        a('settings',**prefs(a,alias1='aa',alias2='first',visibility='public',assets=False,balance=False,notes=False,uid=False))
        public('register',422,name='AA',**creds);b('settings',422,**prefs(b,alias1='alpha'))
        assert public('view',name='first')['title']=='alpha的三角洲账本'
        assert a('me')['names']==['alpha','aa','first']
        assert not a('view',name='aa')['sync']
        sql("UPDATE users SET game='{}',verified=1 WHERE uid=10001")
        for n in ['alpha','aa','first']:
            owner=a('view',name=n)
            assert owner['sync'] and owner['verify'] and owner['required'] and 'balance' not in owner
            for visitor in [b,public]:
                data=visitor('view',name=n)
                assert not data['sync'] and not data['verify'] and not data['required']
        sql("UPDATE users SET settings=json_set(settings,'$.sync',json('true')) WHERE uid=10001")
        assert public('view',name='aa')['sync'] and not public('view',name='aa')['required']
        assert not public('view',name='aa',entry=True).get('autoSync')
        sql("UPDATE users SET verified=0,last_ok=unixepoch()-1801 WHERE uid=10001")
        assert public('view',name='first',entry=True)['autoSync']
        assert not public('view',name='alpha').get('autoSync')
        sql("UPDATE users SET settings=json_set(settings,'$.sync',json('false')) WHERE uid=10001")
        assert not public('view',name='aa',entry=True).get('autoSync')
        assert a('view',name='alpha',entry=True)['autoSync']
        for scenario in ["last_ok=unixepoch()-1799", "last_sync=unixepoch()", "stats=json_object('expired',1)", "stats=json_object('limitedUntil',unixepoch()+60)"]:
            sql("UPDATE users SET last_ok=0,last_sync=0,stats='{}',"+scenario+" WHERE uid=10001")
            assert not a('view',name='aa',entry=True).get('autoSync')
        sql("UPDATE users SET stats='{}' WHERE uid=10001")
        sql("UPDATE users SET game=NULL,verified=0,settings=json_set(settings,'$.sync',json('false')) WHERE uid=10001")
        b('settings',**prefs(b,alias1=(b('me')['names']+[''])[1],visibility='password',viewPass='private-page'))
        public('view',423,name='beta');public('unlock',name='beta',password='private-page');public('view',name='beta')
        b('settings',**prefs(b,alias1=(b('me')['names']+[''])[1],visibility='private'));public('view',403,name='beta')
        now=int(time.time());first=a('me')['first'];bj=lambda s:datetime.datetime.fromtimestamp(s,datetime.timezone(datetime.timedelta(hours=8))).strftime('%Y-%m-%dT%H:%M')
        midnight=(now+28800)//86400*86400-28800
        sql("UPDATE users SET first_day=? WHERE uid=10001",(midnight-86400,))
        def check_income(expected):
            for data in (a('view',name='alpha',manage=True),public('view',name='aa')):
                assert data['defaultIncomeDay']==expected, data['defaultIncomeDay']
        check_income('today')
        sql("INSERT INTO games VALUES(10001,'prev',?,'2202',1,0,0,NULL)",(midnight-1,))
        check_income('yesterday')
        sql("INSERT INTO games VALUES(10001,'special',?,'3931',1,0,999,NULL)",(midnight,))
        check_income('yesterday')
        sql("INSERT INTO games VALUES(10001,'current',?,'2202',1,0,-15,NULL)",(midnight,))
        check_income('today')
        sql("INSERT INTO games VALUES(10001,'offset',?,'2202',1,0,15,NULL)",(midnight,))
        check_income('today')
        sql("DELETE FROM games WHERE uid=10001 AND room IN ('prev','special','current','offset')")
        sql("UPDATE users SET first_day=? WHERE uid=10001",(first,))
        for uid,id_,code,net in [(10001,'a','2202',123),(10001,'b','3931',999),(10002,'a','2202',-47),(10001,'c','9999',555)]:
            sql("INSERT INTO games VALUES(?,?,?,?,1,500,?,NULL)",(uid,id_,now,code,net))
        sql("UPDATE users SET asset=? WHERE uid=10001",(json.dumps({'at':now,'total':500,'balance':15}),))
        def personal():return a('view',name='alpha',manage=True)
        a('rules',422,maps=['3931'],rate=200000);a('include',422,room='b',manual=True);b('include',422,room='b',manual=True)
        fields=dict(title='测试目标',start=bj(first),amount='100',currency='hafu',note='sensitive')
        a('goal',kind='net',**fields);a('goal',422,kind='net',**fields)
        o=personal();assert o['today']==123 and o['goal']['done']==123 and o['goal']['state']=='已达成'
        assert b('view',name='beta',manage=True)['today']==-47
        summary=a('view',name='alpha',manage=True,trend=True)
        assert summary['trend'][-1][1:]==[123,1,1]
        shared=public('view',name='aa',size=1,manage=True,trend=True)
        assert 'trend' not in shared and 'day' not in shared
        chart=public('view',name='aa',size=1,trend=True)
        assert chart['trend']==summary['trend'] and chart['day']==summary['day']
        for hidden in ('games','today','yesterday'):
            a('settings',**prefs(a,alias1='aa',alias2='first',**{hidden:False}))
            for viewer in [a,public]:
                limited=viewer('view',name='aa',trend=True)
                assert 'trend' not in limited and 'day' not in limited
            a('settings',**prefs(a,alias1='aa',alias2='first',**{hidden:True}))
        assert len(shared['matches'])==1 and shared['count']==3 and not {'uid','total','balance'}&shared.keys() and 'sensitive' not in json.dumps(shared)
        a('adjust',id=o['goal']['id'],currency='rmb',amount='0.01');assert personal()['goal']['target']==2100
        a('adjust',id=o['goal']['id'],minus=True,currency='hafu',amount='2000')
        a('include',room='a',manual=False);assert personal()['goal']['done']==0
        rows=public('view',name='aa',size=10)['matches']
        assert all('manual' not in m and 'id' not in m for m in rows)
        assert {w for w in ('手动排除','巅峰赛','尚未识别') if any(w in m.get('why','') for m in rows)}=={'手动排除','巅峰赛','尚未识别'}
        a('include',room='a',manual=None);a('archive',id=o['goal']['id'])
        assert len(a('history'))==1 and not b('history')
        a('rules',maps=[],rate=300000);assert a('history')[0]['done']==123
        for kind,value in [('balance',15),('total',500)]:
            a('goal',kind=kind,**fields);g=personal()['goal'];assert g['done']==value
            assert 'goal' not in public('view',name='aa')
            a('archive',id=g['id'])
        a('range',first=bj(first-86400))
        sql("UPDATE users SET asset=? WHERE uid=10001",(json.dumps({'at':now-7200,'total':310,'balance':35}),))
        a('goal',kind='total',amount='1000',title='限时资产',start=bj(now-10800),end=bj(now-3600))
        sql("UPDATE users SET asset=? WHERE uid=10001",(json.dumps({'at':now+1,'total':1100,'balance':30}),))
        assert personal()['goal']['done']==310 and personal()['goal']['state']=='已到期'
        a('archive',id=personal()['goal']['id'])
        a('settings',**prefs(a,alias1='aa',alias2='first',visibility='public',games=False,today=False,yesterday=False,goal=False))
        shared=public('view',name='aa');assert not {'today','yesterday','defaultIncomeDay','matches','goal','third'}&shared.keys()
        with concurrent.futures.ThreadPoolExecutor(10) as pool:
            def check(i):
                if i%2==0:assert public('view',name='aa')['title'].startswith('alpha')
                else:assert b('view',name='beta',manage=True)['today']==-47
            list(pool.map(check,range(100)))
        print('PASS isolation, privacy, special maps, goal types and 100 concurrent-batch reads')
        b('manage',403,action='signout',uid=10001)
        a('manage',422,action='disable',uid=10001)
        a('manage',action='private',uid=10002)
        assert b('me')['settings']['visibility']=='private'
        a('manage',action='signout',uid=10002);b('me',401)
        b('login',name='beta',password=creds['password'])
        for _ in range(2):a('manage',action='disable',uid=10002)
        b('me',401);a('manage',action='enable',uid=10002)
        b('login',name='beta',password=creds['password']);b('close',current=creds['password']);assert b('me')['closing']
        b('restore');assert b('me')['uid']==10002
        def digest(x):return base64.urlsafe_b64encode(hashlib.blake2s(x.encode()).digest()).decode().rstrip('=')
        # Insert a single-use test challenge into the temporary database, never a production route.
        sql('INSERT INTO tickets VALUES(?,NULL,?,?,?)',(digest('test'),'captcha',digest('correct'),now+300))
        q=public('questions',name='alpha',challenge='test',answer='correct')
        reset=dict(name='alpha',ticket=q['ticket'],a1='orange',a2='cat',password='reset-me-now',repeat='reset-me-now')
        public('recover',**reset);public('recover',422,**reset);a('me',401);a('login',name='alpha',password=reset['password'])
        b('close',current=creds['password']);sql('UPDATE users SET closing=1 WHERE uid=10002')
        file=a('backup')['file'];assert (f/file).is_file()
        p.terminate();p.wait()
        with sqlite3.connect(f/file) as old,sqlite3.connect(db) as restored:old.backup(restored)
        p=start();time.sleep(.3)
        assert a('me')['uid']==10001 and len(a('history'))==4
        assert sql('PRAGMA quick_check')==[('ok',)] and not sql('pragma foreign_key_check')
        assert not sql('select * from users where uid=10002')
        public('available',name='beta')
        for _ in range(100):
            files=list((f/'logs').glob('*.log'))
            raw=''.join(log.read_text() for log in files)
            if '"/api/available"' in raw and raw.endswith('\n'):break
            time.sleep(.02)
        entries=[json.loads(line) for line in raw.splitlines()]
        assert len(entries)>100 and len({row['trace'] for row in entries})==len(entries)
        assert all(row['direction']=='in' and row['ms']>=0 and row['at'].endswith('+08:00') for row in entries)
        assert any(row['endpoint']=='/u/{name}' for row in entries)
        assert any(row['endpoint']=='/api/me' and row['status']==401 for row in entries)
        assert all(x not in raw for x in ['private-example','secret-query','secret-key','private-cookie','protected-test','first pet','reset-me-now'])
        assert all(log.stat().st_mode&0o777==0o600 for log in files)
        assert (f/'logs').stat().st_mode&0o777==0o700
        print('PASS request logging, redaction, permissions and append after restart')
        print('PASS recovery, revocation, suspension, cancellation, deletion, backup and restore')
    finally:p.terminate();p.wait()
tmp_root=pathlib.Path(__file__).resolve().parents[1]/'.local'/'tmp'
tmp_root.mkdir(mode=0o700,parents=True,exist_ok=True)
with tempfile.TemporaryDirectory(dir=str(tmp_root),prefix='hafu-test-') as t:run(t)
