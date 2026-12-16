import json
from pathlib import Path
HERE=Path(__file__).parent
p=HERE/'assessments.json';d=json.loads(p.read_text())
d['findings']=[{
 'severity':'P3',
 'title':'The target-deletion notice disappears with the editor',
 'body':'Requirement: design note 3 section 4.2 says, "A deletion closes the editor with \\"The colour was deleted\\"."\n\nReproduce: open Red in the editor, drag a pending colour, then delete Red through colour.swatch.delete. The preview clears and the editor closes, but the main window still says "Colour opened" and shows no deletion notice. Expected the specified deletion message to reach the person. The editor sets its own line before colourEditorDone closes its OS window; no surviving window displays it. Evidence: reviews/evidence/M7-C7.1b-r2-live/step10.json (deletenotice and deleteresponsive), step10-deletecleared-drawingView.png.'
}]
p.write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
