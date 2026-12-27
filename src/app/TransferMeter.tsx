import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { fileSize } from "./FileTabs";

type Sample = [chat:string,id:string,outgoing:boolean,peer:string,bytes:number,rate:number];
type Progress = {bytes:number;rate:number;updated:number};

function remaining(seconds:number,fa:boolean){
  const n=Math.ceil(seconds);
  const hh=Math.floor(n/3600), mm=Math.floor(n/60)%60;
  const clock=[...(hh?[hh]:[]),mm,n%60].map(v=>String(v).padStart(2,"0")).join(":");
  return <>{fa?"زمان باقی‌مانده":"Remaining"} <bdi dir="ltr">{clock}</bdi></>;
}

export function TransferMeter({chat,id,outgoing,size,progress,fa,sharedUpload,label}:{
  chat:string;id:string;outgoing:boolean;size:number;progress:number;fa:boolean;sharedUpload:boolean;label:string;
}){
  const [samples,setSamples]=useState<Record<string,Progress>>({});
  useEffect(()=>{
    let active=true;
    const subscription=listen<Sample>("lanword-speed",({payload:[room,key,sent,peer,bytes,rate]})=>{
      if(!active || chat!==room || key!==id || outgoing!==sent)return;
      const updated=performance.now();
      setSamples(prev=>{
        if(sharedUpload && bytes>=size){
          const next={...prev};
          delete next[peer];
          return next;
        }
        return {...prev,[peer]:{bytes,rate,updated}};
      });
    });
    return ()=>{active=false;void subscription.then(stop=>stop());};
  },[chat,id,outgoing,sharedUpload,size]);

  useEffect(()=>{
    const fresh=Object.values(samples).filter(s=>s.rate>0);
    if(!fresh.length)return;
    const cutoff=Math.min(...fresh.map(s=>s.updated))+3000;
    const timer=setTimeout(()=>{
      const now=performance.now();
      setSamples(prev=>{
        const next={...prev};
        for(const [key,s] of Object.entries(prev)){
          if(now-s.updated>=2999){
            if(sharedUpload)delete next[key];
            else next[key]={...s,rate:0};
          }
        }
        return next;
      });
    },Math.max(1,cutoff-performance.now()));
    return ()=>clearTimeout(timer);
  },[samples,sharedUpload]);

  const streams=Object.values(samples);
  if(sharedUpload && !streams.length)return null;
  const speed=streams.reduce((n,s)=>n+s.rate,0);
  const bytes=streams.length?Math.min(...streams.map(s=>s.bytes)):progress;
  const eta=Math.max(...streams.map(s=>(size-s.bytes)/s.rate));
  const pct=Math.min(100,Math.floor(bytes*100/Math.max(1,size)));
  return <div className="text-[12px] [color:var(--caption)] mx-0 my-2 [&_progress]:block [&_progress]:w-full [&_progress]:mt-1.5 [&_progress]:accent-accent">
    <span>{sharedUpload ? (fa?"در حال ارسال":"Uploading")+" · "+streams.length : label} · <bdi>{pct}%</bdi></span>
    <progress aria-label={label} max={Math.max(1,size)} value={bytes}/>
    {speed>0 && bytes<size && <div className="[&>bdi]:text-accent-text [&>bdi]:font-semibold flex justify-between [gap:4px_12px] flex-wrap text-[11px] tabular-nums mt-[5px]">
      <bdi dir="ltr">{fileSize(speed)}/s</bdi>
      {Number.isFinite(eta) && <span>{remaining(eta,fa)}</span>}
    </div>}
  </div>;
}
