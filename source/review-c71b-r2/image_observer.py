"""Observe texture request sizes via diagnostics network events; leave host functions untouched."""
import json

class Images:
    def __init__(self,page):
        self.page=page;self.rows={};original=page.ws.recv
        def receive():
            raw=original()
            try:
                message=json.loads(raw);params=message.get('params',{});method=message.get('method');ident=params.get('requestId')
                if method=='Network.requestWillBeSent' and 'canvas_image' in params.get('request',{}).get('url',''):
                    request=params['request'];row={'requestId':ident};self.rows[ident]=row
                    if request.get('postData'):self.decode(row,request['postData'])
                elif method=='Network.responseReceived' and ident in self.rows:
                    self.rows[ident]['ok']=200<=params['response']['status']<300
                elif method=='Network.loadingFailed' and ident in self.rows:self.rows[ident]['ok']=False
            except (ValueError,KeyError,TypeError):pass
            return raw
        page.ws.recv=receive
        page.call('Network.enable',{'maxPostDataSize':65536})
    @staticmethod
    def decode(row,body):
        decoded=json.loads(body)
        if isinstance(decoded.get('json'),str):decoded=json.loads(decoded['json'])
        row.update({k:decoded.get(k) for k in ('image','maxSide')})
    def result(self):
        for row in list(self.rows.values()):
            if 'image' not in row:
                answer=self.page.call('Network.getRequestPostData',{'requestId':row['requestId']})
                if answer.get('result',{}).get('postData'):self.decode(row,answer['result']['postData'])
        return list(self.rows.values())
