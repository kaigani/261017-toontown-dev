import json
from pathlib import Path
p=Path(__file__).parent/'assessments.json';d=json.loads(p.read_text());title='Delete Colour remains enabled without a selected swatch'
if not any(f['title']==title for f in d['findings']):
 d['findings'].append({'severity':'P2','title':title,'body':'Requirement: spec 03_colour.md line 229 lists Edit Colour and Delete Colour as enabled when "A swatch is selected".\n\nReproduce: select Rev Colours, delete its six swatches through the agent interface, and read colour.current.get / colour.swatch.list: colourId is null and the list is empty. Delete Colour remains enabled, with title "Delete Colour"; a real click opens "invalid parameters for colour.swatch.delete: /colourId: required" and makes no history step. Expected a disabled Delete Colour control with its reason. Evidence: reviews/evidence/M7-C7.1b-r2-live/step25.json (emptyState and emptyDeleteMessage), step25-empty-palette.png and step25-empty-delete-result.png.'})
p.write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
