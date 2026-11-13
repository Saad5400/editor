"""Plant each bug in turn, run the tests, report which were caught.

Usage: python3 tools/mutants/run.py tools/mutants/<part>.py
Run it on a copy of the tree (MUT_ROOT=/path/to/copy): a bug is planted by editing a source file in place.
A test run that does not end within MUT_LIMIT seconds (240) counts as caught. Some planted bugs make
the code loop and fill memory: run under a limit, for example `ulimit -v 6000000`.
The lists are kept in step with the code by hand: a bug whose place in the code is gone is reported as SKIP."""
import subprocess, sys, os, signal
ROOT=os.environ.get('MUT_ROOT', os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
LIMIT=int(os.environ.get('MUT_LIMIT','240'))
spec={}
exec(open(sys.argv[1]).read(), spec)
env=dict(os.environ, PATH=os.path.expanduser('~/.cargo/bin')+':'+os.environ['PATH'])
def stop(*_):
    raise KeyboardInterrupt
signal.signal(signal.SIGTERM, stop)
# MUT_PART="a:b" runs only that slice of the list, for running a long list in pieces side by side.
first, _, last = os.environ.get('MUT_PART', ':').partition(':')
chosen = spec['MUTANTS'][int(first or 0):int(last) if last else None]
# A copy made again from the tree gets its files' old times back, and cargo would then take what it built
# from the last planted bug of an earlier list for current. Mark every source file as changed now.
for folder, _, files in os.walk(ROOT):
    # Told from the copy's own top: the copy itself may stand under a folder named target.
    inside = '/' + os.path.relpath(folder, ROOT)
    if '/target' in inside or '/.git' in inside:
        continue
    for file in files:
        if file.endswith('.rs'):
            os.utime(os.path.join(folder, file))
# With nothing planted the tests must pass, or every bug would count as caught.
clean=subprocess.run(spec['CMD'],shell=True,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
if clean.returncode!=0:
    print('ABORT the tests fail before any bug is planted', flush=True); print(clean.stdout[-1500:], flush=True); sys.exit(2)
caught=0
for name, path, old, new in chosen:
    full=os.path.join(ROOT,path); src=open(full).read()
    if src.count(old)!=1:
        print(f'SKIP  {name}: anchor found {src.count(old)} times', flush=True); continue
    open(full,'w').write(src.replace(old,new))
    hung=False
    try:
        p=subprocess.Popen(spec['CMD'],shell=True,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,start_new_session=True)
        try:
            out,_=p.communicate(timeout=LIMIT)
        except subprocess.TimeoutExpired:
            os.killpg(p.pid, signal.SIGKILL); out,_=p.communicate(); hung=True
    finally:
        open(full,'w').write(src)
    if hung:
        caught+=1; print(f'caught   {name} (the tests never ended)', flush=True)
    elif 'error[' in out or 'could not compile' in out:
        print(f'BUILD {name}', flush=True); print(out[-600:], flush=True)
    elif p.returncode!=0:
        caught+=1; print(f'caught   {name}', flush=True)
    else:
        print(f'SURVIVED {name}', flush=True)
print(f'{caught}/{len(chosen)} caught', flush=True)
