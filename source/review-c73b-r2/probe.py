import run,json
p=run.D.Cdp(run.D.CDP_PORT)
print(p.js('({dpr:devicePixelRatio,width:innerWidth,height:innerHeight,props:document.querySelector("[data-tt-id=properties]")?.getBoundingClientRect().toJSON(),buttons:[...document.querySelectorAll(".preset-button")].slice(0,10).map(e=>({text:e.textContent,rect:e.getBoundingClientRect().toJSON()}))})'))
