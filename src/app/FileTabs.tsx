import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Button, Dialog, Spinner, Tabs } from "@radix-ui/themes";
import { FileIcon, ImageIcon, OpenInNewWindowIcon } from "@radix-ui/react-icons";
import { Gallery } from "./Media";
import { ToolButton } from "./ui";
import type { Message } from "./types";
import type { Strings } from "./strings";

export type ChatFile = Pick<Message,"id"|"peer"|"outgoing"|"time"> & { file: NonNullable<Message["file"]> };
const image = (m:ChatFile) => m.file.mime.startsWith("image/") && m.file.size <= 16 * 1024 ** 2;
const media = (m:ChatFile) => /^(image|audio|video)\//.test(m.file.mime) || /\.(mp4|mov|webm|mkv|wav|mp3|ogg|bmp|heic)$/i.test(m.file.name);
const args = ({id, peer, outgoing}: ChatFile) => ({id, peer, outgoing});

export function fileSize(bytes:number) {
  const scale = bytes >= 1024**3 ? 3 : bytes >= 1024**2 ? 2 : bytes >= 1024 ? 1 : 0;
  return (bytes / 1024**scale).toFixed(scale ? 1 : 0) + " " + ["B","KiB","MiB","GiB"][scale];
}

function useFiles(peer:string) {
  const [files,setFiles] = useState<ChatFile[] | null>();
  useEffect(()=>{
    let active=true;
    let version=0;
    async function read(){
      const request=++version;
      const data=await invoke<ChatFile[]>("chat_files",{peer}).catch(()=>null);
      if(active && request===version) setFiles(data);
    }
    void read();
    const listener=listen<string|null>("lanword-change",({payload})=>{
      if(!payload || payload===peer) void read();
    });
    return ()=>{active=false;void listener.then(stop=>stop());};
  },[peer]);
  return files;
}

export function ChatGallery({peer,start,close,fa}:{peer:string;start:string;close:()=>void;fa:boolean}){
  const files=useFiles(peer);
  return <Gallery images={files?.filter(image).reverse() ?? []} start={start} close={close} fa={fa}/>;
}

// Serialize full-size decodes and retain only small previews in the grid.
let pendingThumbnail = Promise.resolve();
async function thumbnail(peer:string,id:string,outgoing:boolean) {
  const src = await invoke<string|null>("preview",{peer,id,outgoing});
  if (!src) return null;
  const picture = new Image();
  picture.src = src;
  await picture.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 192;
  const side = Math.min(picture.naturalWidth,picture.naturalHeight);
  const ctx=canvas.getContext("2d");
  if (!ctx || !side) return null;
  ctx.drawImage(picture,(picture.naturalWidth-side)/2,(picture.naturalHeight-side)/2,side,side,0,0,192,192);
  return canvas.toDataURL("image/webp",0.82);
}

function Thumbnail({item}:{item:ChatFile}){
  const target=useRef<HTMLSpanElement>(null);
  const [url,setUrl]=useState<string|null>();
  const {peer,id,outgoing}=item;
  useEffect(()=>{
    let version=0;
    const observer=new IntersectionObserver(([entry])=>{
      const request=++version;
      if(!entry.isIntersecting){setUrl(undefined);return;}
      pendingThumbnail=pendingThumbnail.then(async()=>{
        if(version!==request)return;
        const src=await thumbnail(peer,id,outgoing).catch(()=>null);
        if(version===request)setUrl(src);
      });
    });
    observer.observe(target.current!);
    return ()=>{version++;observer.disconnect();};
  },[peer,id,outgoing]);
  return <span className="size-full grid place-items-center" ref={target}>{url ? <img className="size-full object-cover min-h-0" alt="" src={url} /> : url===null ? <ImageIcon/> : <Spinner/>}</span>;
}

export function FileTabs({peer,fa,t,calendar}:{peer:string;fa:boolean;t:Strings;calendar?:string}){
  const files=useFiles(peer);
  const [selected,setSelected]=useState<string>();
  const [tab,setTab]=useState("media");
  const [limit,setLimit]=useState(24);
  const [error,setError]=useState(false);
  if(!files)return files===null ? <p role="alert">{t.failed}</p> : <Spinner/>;
  const photos=files.filter(media);
  const items=tab==="media"?photos:files;
  const date=new Intl.DateTimeFormat(fa?"fa":"en",{calendar:calendar||undefined,dateStyle:"medium"});
  function open(item:ChatFile,folder=false){
    setError(false);
    if(!folder && image(item))setSelected(item.id);
    else void invoke(folder?"reveal_file":"open_attachment",args(item)).catch(()=>setError(true));
  }
  return <Tabs.Root className="file-library **:[[role=tablist]]:shrink-0" dir={fa?"rtl":"ltr"} value={tab} onValueChange={v=>{setTab(v);setLimit(24);setError(false);}}>
    <Tabs.List size="1">
      <Tabs.Trigger value="media">{fa?"رسانه":"Media"} ({photos.length.toLocaleString(fa?"fa":"en")})</Tabs.Trigger>
      <Tabs.Trigger value="files">{fa?"فایل‌ها":"Files"} ({files.length.toLocaleString(fa?"fa":"en")})</Tabs.Trigger>
    </Tabs.List>
    {error && <small className="block text-danger pbs-2" role="alert">{fa?"فایل باز نشد. پوشه را بررسی کنید.":"Cannot open file. Check its folder."}</small>}
    <Tabs.Content key={tab} value={tab} className="max-h-[min(46vh,360px)] overflow-y-auto px-0.5 py-2.5">
      {!items.length && <p className="text-muted text-[13px] px-1 py-5.5 text-center">
        {tab === "media" ? (fa ? "رسانه‌ای در این گفت‌وگو نیست." : "No media in this chat.")
          : (fa ? "فایلی در این گفت‌وگو نیست." : "No files in this chat.")}
      </p>}
      <div className={tab === "media" ? "grid grid-cols-[repeat(auto-fill,minmax(78px,1fr))] gap-1.25" : undefined}>
        {items.slice(0,limit).map(item=>{
          const name=item.file.name;
          const key=item.id+item.outgoing;
          const details=date.format(item.time)+" · "+fileSize(item.file.size);
          return tab==="media" ? <button className="aspect-square bg-subtle rounded-lg overflow-hidden min-w-0 hover:[box-shadow:0_0_0_2px_var(--ring)]" type="button" key={key} title={name+" · "+details} aria-label={name} onClick={()=>open(item)}>
            {image(item)?<Thumbnail item={item}/>:<bdi className="truncate block text-[11px] p-1.5">{name}</bdi>}
          </button> : <div className="flex items-center gap-1.5 px-1 rounded-lg hover:bg-subtle" key={key}>
            <button className="flex-1 flex items-center text-start gap-2.5 min-w-0 py-2.25 [&_svg]:size-4.75 [&_svg]:text-accent-text [&_svg]:flex-none" type="button" onClick={()=>open(item)} title={name}>
              {image(item)?<ImageIcon/>:<FileIcon/>}
              <span className="min-w-0"><bdi className="truncate block font-[550] text-[13px]">{name}</bdi><small className="block text-[11px] text-muted">{details}</small></span>
            </button>
            <ToolButton label={t.revealFile} onClick={()=>open(item,true)}><OpenInNewWindowIcon/></ToolButton>
          </div>;
        })}
      </div>
      {limit<items.length && <Button className="flex m-[12px_auto_0]" size="1" variant="soft" type="button" onClick={()=>setLimit(n=>n+24)}>{fa?"بیشتر":"Show more"}</Button>}
    </Tabs.Content>
    {selected && <Gallery images={photos.filter(image).reverse()} start={selected} close={()=>setSelected(undefined)} fa={fa}/>}
  </Tabs.Root>;
}

export function RoomLibrary({peer,title,fa,t,calendar,close}:{peer:string;title:string;fa:boolean;t:Strings;calendar?:string;close:()=>void}){
  return <Dialog.Root open onOpenChange={v=>{if(!v)close();}}>
    <Dialog.Content maxWidth="430px" aria-describedby={undefined}>
      <Dialog.Title size="4"><bdi>{title}</bdi></Dialog.Title>
      <FileTabs peer={peer} fa={fa} t={t} calendar={calendar}/>
      <Button type="button" variant="soft" color="gray" mt="3" onClick={close}>{t.close}</Button>
    </Dialog.Content>
  </Dialog.Root>;
}
