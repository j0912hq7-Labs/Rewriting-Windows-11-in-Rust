"""Generate the user-selected native Windows feature routes and desktop policy against the actual new offline hives.
The old desktop settings are replayed by checked value, never by loading a pre-Hyper-V hive into a new image.
"""
from pathlib import Path
import sys,shutil,collections
sys.path.insert(0,str(Path(__file__).resolve().parent))
from nav8 import *
import importlib.util
spec=importlib.util.spec_from_file_location('s2c_n8_stage7',HOME/'stage7.py')
s7=importlib.util.module_from_spec(spec);spec.loader.exec_module(s7)
batch6=s7.batch6
from assembleplain5 import cmd,prior,RECOVERY
STUDY8=HOME/'hv08'
CAPTURE='ce56c103c61350e9735b9f0ef2edabd9c265d87407d617adbf5a9b31cf6270b0'
ok(h(HOME/'nav8.py')=='7b93f5c6a1bf23f2d9777998c623d6ce501af6c789693779e8a64d8493c143fd' and h(HOME/'stage7.py')=='f8c5befcd9ce92523f474a8cd151fbcec96e94021948c6ce4aad77e1f4c9b388'and h(SV/'assembleplain5.py')=='f05d5f05d25b33c796144061f84bae26cf957aa4a40628f86dbdc79169dc45b2'and h(HOME/'hvcapture8.py')==CAPTURE,'replay code')
NAVPIN='73227569c6e78275b9eacfda72e2892e6c09478e2c208b1de4359e2dbe524516'
NAVDOC=j(NAV/'model.json',NAVPIN)
MENU8=HOME/'arke/native8/menu08'
COMPILER8='a71ffcc280473dc685ffcf65ea1069d8c059b605d15be4e114291705bf421b93'
ARKE8='9bbc29598ffb07dc173ec322e27d4df6379d9633827ce787b9654c08177d7a02'
TRUNK='f1b6b174ac12ffbbf69d0030ffc80037c0174b2005f6229bfb08e51b89211fab'
SRCPIN8='be56f6eb059e69dcde33df3a4c811a02eeb7b1a610f14c1a83e5ac633d42e2a2'
CABFILES={XPS+'/'+name:pin for name,pin in CABS.items()}
CBS8=r'Microsoft\Windows\CurrentVersion\Component Based Servicing\Packages'
KIT8=F/'n8'
CASES={'model8':'test6','sv08q':'test7','sv08':'test8'}
def config8(label):
    case=CASES[label];q=STUDY8/case
    return q,HOME/label,KIT8/label
def proveMenu():
    doc=j(MENU8/'verified.json',COMPILER8)
    ok(doc['results']==[['390','0','14']]and doc['source']==TRUNK and doc['binary']['sha256']==h(MENU8/'explorer.exe')==ARKE8 and h(MENU8/'source.zip')==SRCPIN8,'compiled Arke')
    ok(doc['releaseReceipt']==h(MENU8/'release-verified.json') and doc['sourceReceipt']==h(MENU8/'source-verified.json'),'source evidence')
    ok(h(MENU8/'test.json')=='0ca232bca58b72c0645471160b390f402079deef1a400a682e8364fdfa52c594'and h(MENU8/'test-comparison.json')=='306fd89c4f01333812897ec2f7fff4c15c2c305ab7d1fe97c97c5080a370afc1','test evidence')
    return doc
def roleState(hive,reglist):
    names={k.lower():k for k in hive.children(CBS8)}
    values={k:hive.get(CBS8+'\\'+names[k],'CurrentState')if k in names else None for k in reglist}
    ok(values==reglist,'protected role state')
    return len(names)
def checkFinal(d,doc):
    for loc in (M,SYS,U):
        p=d/Path(loc).name
        with Hive(p)as hv:
            if loc in (M,SYS):verify(hv,loc)
            if loc==M:
                ok(roleState(hv,doc['packageStates'])==doc['packageCount'],'same package keys')
                for (key,name),val in VALUES.items():ok(hv.read(key,name)==val,name)
                for k,v in T0['edition'].items():ok(hv.get(r'Microsoft\Windows NT\CurrentVersion',k)==v,'edition '+k)
                ok(hv.get(VIS,HIDE)==fb.POLICY.rstrip(';')+';about','about visibility')
                ok(not hv.get(r'Policies\Microsoft\WindowsStore','AutoDownload'),'Store allowed')
            for op in BASE5['changes'][loc]['operations']:
                if op.get('removed_key'):
                    with hv.key(op['key'],optional=True)as child:ok(not child,'removed key')
                elif loc==M and op['key']==VIS and op['name']==HIDE:continue
                else:ok(hv.read(op['key'],op['name'])==op['after'],'changed behavior '+op['key'])
def select8(label,pin):
    q,root,top=config8(label)
    doc=j(q/'verified.json',pin)
    src=Path(doc['image'])
    ok(doc['program']==CAPTURE and src==D/'sxs6'/('hv08'+q.name)/'ref/QA.WIM'and doc['edition']['EditionID']=='IoTEnterprise' and doc['edition']['BuildLabEx']==T0['edition']['BuildLabEx'],'conversion source')
    check=j(q/'focus.json',doc['focus'])
    ok(check['proof']['kinds']['content']==345 and not check['delta']['changed'],'original Hyper-V binaries')
    if label!='model8':
        ok(check['proof']['packages']==144 and check['proof']['manifests']==445 and not check['delta']['missing'],'full OEM selection')
        ok(set(doc['packageStates'].values())<={64,112}and len(doc['packageStates'])==144,'all OEM packages registered')
    ok(h(q/'wim-inventory.jsonl.gz')==doc['inventory'],'base inventory')
    return doc
def replay8(label,pin):
    q,root,top=config8(label)
    doc=select8(label,pin)
    if not root.exists():mkdir(root)
    dest=root/'profile'
    if not dest.exists():mkdir(dest)
    base=dest/'before-native'
    if not base.exists():mkdir(base)
    changed={};extra={}
    for loc in [U,SYS,M]:
        source=q/Path(loc).name;original=doc['files'][loc]
        ok(h(source)==original['sha256'],'actual new hive')
        old=BASE5['changes'][loc]['operations']
        d=base if loc!=U else dest
        path=d/source.name
        if not path.exists():
            with Hive(source)as h0:
                for op in old:
                    name=op['key']
                    ok(not any(q in name.lower()for q in ['component based servicing','softwareprotectionplatform','windows nt\\currentversion\\spp','winlogon\\notify']),'policy scope')
                    if op.get('removed_key'):h0.remove_key(name)
                    else:
                        val=op['name'];ok(h0.read(name,val)==op['before'],'precondition '+name+' '+val)
                        apply_value(h0,name,val,op['after'])
                rec=h0.export(path)
                ok(rec['operations']==old,'only the agreed desktop changes')
                write(d/(source.name+'.json'),rec)
        z=j(d/(source.name+'.json'))
        ok(z['operations']==old and z['original']==original['sha256']and z['new']==h(path),'exact replay')
        changed[loc]=z
        if loc==U:continue
        actual=dest/source.name
        if not actual.exists():
            with Hive(path)as hv:
                if loc==M:
                    fb.verify(hv)
                    for (key,name),val in VALUES.items():
                        ok(hv.read(key,name)is None,'new serving location')
                        apply_value(hv,key,name,val)
                amend(hv,loc)
                rec=hv.export(actual)
            write(dest/(source.name+'.json'),rec)
        rec=j(dest/(source.name+'.json'))
        ok(rec['new']==h(actual)and rec['original']==h(path)and len(rec['operations'])==(3 if loc==M else 1),'additional changes')
        extra[loc]=rec
    checkFinal(dest,doc)
    routes=resources()
    ok(routes==NAVDOC['routes']and len(routes)==4,'four native destinations')
    for loc,rec in routes.items():
        raw=read(NAV/Path(loc).name,rec['sha256'])
        ok(b'S2CFeatures.exe'not in raw and b'OptionalFeatures.exe'in raw and b'ServerManager.exe -arw'not in raw and b'SettingsPageAbout'not in raw,'native function routes')
        f=dest/Path(loc).name
        if not f.exists():write(f,raw)
        ok(h(f)==rec['sha256'],'XML projection')
    menu=proveMenu()
    changes={k:(extra[k]['new']if k in extra else v['new'])for k,v in changed.items()}
    proof=dict(label=label,source=pin,navigation=NAVPIN,program=h(Path(__file__)),stagePolicy=TEMPLATE,desktop=COMPILER8,desktopTree=menu['source'],changes=changed,extra=extra,hives=changes,routes=routes,features=NATIVE,information='msinfo32.exe',aboutPolicy='hide:about',licensedTermUnchanged=True,serviceStart={'storqosflt':2})
    if not(dest/'verified.json').exists():write(dest/'verified.json',proof)
    ok(j(dest/'verified.json')==proof,'unchanged profile')
    print('profile',label,h(dest/'verified.json'),flush=True)
    return proof
