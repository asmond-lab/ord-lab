import json,sys
sys.path.insert(0,'.')
from ordr import action_audit as A
fams=A.families()
out=[]
for f in fams:
    out.append({'id':f['stable_id'],'fidelity':f['fidelity'],'reason':f['fidelity_reason'],'remaining':f['remaining_unmodelled'],'engine_external':f.get('engine_external',[])})
json.dump({'n':len(fams),'fams':out},open(r'C:/Users/123/OmO Projects/ord-lab/scratch_fams.json','w',encoding='utf-8'),ensure_ascii=False)
print(len(fams))
print([ (f['stable_id'],f['fidelity']) for f in fams][:5])
