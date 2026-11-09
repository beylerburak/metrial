import os,json,pathlib,sys
root=pathlib.Path(os.environ['METRIAL_TEST_REPO'])
os.environ.update(json.loads(pathlib.Path('/tmp/backups-e2e/env.json').read_text()))
os.chdir(root)
os.execv(root/'target/debug/metrial',['metrial']+sys.argv[1:])
