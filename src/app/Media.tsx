import { useEffect, useState } from "react";
import { Dialog, Spinner, TextField } from "@radix-ui/themes";
import { ChevronLeftIcon, ChevronRightIcon, Cross2Icon, MinusIcon, PlusIcon } from "@radix-ui/react-icons";
import { invoke } from "@tauri-apps/api/core";
import { ToolButton } from "./ui";
import type { Message } from "./types";

export function Gallery({ images, start, close, fa }: { images: Pick<Message,"id"|"peer"|"outgoing"|"file">[]; start: string; close:()=>void; fa:boolean }) {
  const [id,setId] = useState(start);
  const index = images.findIndex(m=>m.id===id);
  const message = images[index];
  const [src,setSrc] = useState<string|null>();
  const [zoom,setZoom] = useState(1);
  const peer = message?.peer;
  const outgoing = message?.outgoing;
  useEffect(()=>{
    if (!peer) return;
    let active=true;
    setSrc(undefined);
    setZoom(1);
    void invoke<string|null>("preview",{peer,id,outgoing}).then(url=>{if(active)setSrc(url);}).catch(()=>{if(active)setSrc(null);});
    return ()=>{active=false;};
  },[id,peer,outgoing]);
  const move=(step:number)=>{if(images[index+step])setId(images[index+step].id);};
  const scale=(delta:number)=>setZoom(z=>Math.max(1,Math.min(5,z+delta)));
  return <Dialog.Root open onOpenChange={v=>{if(!v) close();}}>
    <Dialog.Content className="gallery [&_:is(h1,h2)]:truncate" aria-describedby={undefined} onKeyDown={e=>{
      if(e.key==="ArrowLeft")move(-1);
      if(e.key==="ArrowRight")move(1);
      if(e.key==="+")scale(.5);
      if(e.key==="-")scale(-.5);
    }}>
      <Dialog.Title size="2" dir="auto">{message?.file?.name}</Dialog.Title>
      <div className="w-full h-[65dvh] overflow-auto [direction:ltr] bg-canvas" onWheel={e=>{if(e.ctrlKey){e.preventDefault();scale(e.deltaY<0?.5:-.5);}}}>
        {message && src ? <img className="object-contain max-w-none" src={src} style={{width:zoom*100+"%",height:zoom*100+"%"}} alt={message.file?.name} onDoubleClick={()=>setZoom(zoom===1?2:1)} /> :
          message && src===undefined ? <Spinner/> : fa?"تصویر در دسترس نیست":"Image unavailable"}
      </div>
      <div className="flex items-center justify-center gap-3.5 mt-3.5 text-[12px]" dir="ltr">
        <ToolButton label={fa?"قبلی":"Previous"} disabled={index<=0} onClick={()=>move(-1)}><ChevronLeftIcon/></ToolButton>
        {index+1}/{images.length}
        <ToolButton label={fa?"بعدی":"Next"} disabled={index===images.length-1} onClick={()=>move(1)}><ChevronRightIcon/></ToolButton>
        <ToolButton label="−" disabled={zoom<=1} onClick={()=>scale(-.5)}><MinusIcon/></ToolButton>
        {zoom*100}%
        <ToolButton label="+" disabled={zoom>=5} onClick={()=>scale(.5)}><PlusIcon/></ToolButton>
        <ToolButton label={fa?"بستن":"Close"} onClick={close}><Cross2Icon/></ToolButton>
      </div>
    </Dialog.Content>
  </Dialog.Root>;
}

const symbols = [
 "😀 grin smile خنده", "😊 happy smile لبخند", "😂 laugh tears خنده اشک", "🙂 smile لبخند", "😉 wink چشمک",
 "😍 love heart عشق قلب", "🤔 think فکر", "😅 sweat خنده عرق", "😮 wow تعجب", "😎 cool عینک", "😢 sad گریه غم",
 "🙏 thanks please تشکر ممنون", "👍 good ok تایید لایک", "👏 clap تشویق", "🙌 celebrate شادی", "🤝 handshake توافق دست",
 "💚 green heart قلب سبز", "❤️ red heart قلب قرمز", "✨ sparkles ستاره", "🎉 party جشن", "🔥 fire آتش", "💯 hundred صد",
 "✅ check done تایید انجام", "👀 eyes چشم", "💡 idea ایده", "📌 pin سنجاق", "☕ coffee قهوه", "🌿 leaf برگ",
 "😁 happy خنده", "🥳 party جشن", "😴 sleep خواب", "😡 angry عصبانی", "👋 hello سلام", "👌 ok تایید", "👎 bad بد",
 "❌ no رد", "⏳ time زمان", "📎 file پیوست", "📅 calendar تقویم", "💼 work کار", "🚀 rocket موشک", "💙 blue heart قلب آبی"
];
export function EmojiPicker({fa,pick}:{fa:boolean;pick:(emoji:string)=>void}){
  const [query,setQuery]=useState("");
  const [counts,setCounts]=useState<Record<string,number>>(()=>{
    try {return JSON.parse(localStorage.getItem("emoji-counts") || "{}");}catch{return {};}
  });
  const matches=symbols.filter(s=>s.includes(query.trim().toLowerCase())).map(s=>s.split(" ")[0]);
  const frequent=matches.filter(e=>counts[e]).sort((a,b)=>counts[b]-counts[a]).slice(0,7);
  function grid(items:string[]){
    return <div className="emoji-grid grid grid-cols-[repeat(7,1fr)] gap-0.5">{items.map(emoji=><button className="motion-safe:[transition:transform_230ms_var(--ease)]
      motion-safe:hover:transform-[translateY(-2px)_scale(1.07)] w-8 h-8.5 rounded-[8px]
      [font:20px_'Segoe_UI_Emoji',sans-serif] hover:bg-soft" type="button" key={emoji} onClick={()=>{
      pick(emoji);
      const next={...counts,[emoji]:(counts[emoji]||0)+1};
      setCounts(next);
      try {localStorage.setItem("emoji-counts",JSON.stringify(next));} catch { /* Session counts still work. */ }
    }}>{emoji}</button>)}</div>;
  }
  return <>
    <TextField.Root size="1" value={query} onChange={e=>setQuery(e.target.value)} placeholder={fa?"جست‌وجوی ایموجی":"Search emoji"} />
    {!query && frequent.length>0 && <><small>{fa?"پرکاربرد":"Frequently used"}</small>{grid(frequent)}</>}
    {matches.length ? grid(matches) : <small>{fa?"نتیجه‌ای نیست":"No matches"}</small>}
  </>;
}
