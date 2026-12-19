def figures(told,shown,start,end,whole):
    period=1000/24;length=end-start+1;cycle=0;previous=start;scheduled={}
    for at,frame,playing in told:
        if not playing or frame is None or not start<=frame<=end:continue
        if frame<previous:cycle+=1
        previous=frame;scheduled.setdefault(cycle*length+frame-start,at)
    if not scheduled:return {'notDone':'No playback clock notifications were recorded.'}
    zero=min(at-index*period for index,at in scheduled.items());cycle=0;previous=start;complete={}
    for row in shown:
        at=row[0];p=row[1] or {};frame=p.get('frame')
        if frame is None or not start<=frame<=end or not p.get('settled'):continue
        if frame<previous:cycle+=1
        previous=frame;complete.setdefault(cycle*length+frame-start,at)
    last=length-1 if whole else max(scheduled);rows=[]
    for index in range(last+1):
        at=complete.get(index);later=[t for i,t in complete.items() if i>index]
        shown_at=at if at is not None else min(later) if later else zero+(last+1)*period
        late=max(0,int((shown_at-(zero+index*period))//period))
        rows.append({'frame':start+index%length,'cycle':index//length,'shown':at is not None,'framesLate':late})
    return {'expected':len(rows),'dropped':sum(not r['shown'] for r in rows),'late':sum(r['framesLate']>0 for r in rows),'worstFramesLate':max(r['framesLate'] for r in rows),'frames':rows,'clockNotifications':len(scheduled)}
