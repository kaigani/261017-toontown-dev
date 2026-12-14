import bootstrap as B
print(B.D.Cdp(B.D.CDP_PORT).js('({ready:document.readyState,text:document.body.innerText.slice(-1200),modal:document.querySelector("[role=dialog]")?.innerText})'))
