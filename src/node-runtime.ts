import {bridge,type NodeRuntimeState} from './bridge';

const esc=(value:unknown)=>String(value??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));

export class NodeRuntimeUI {
  state:NodeRuntimeState|null=null;
  error='';
  busy=false;
  private checking=false;
  constructor(private changed:()=>void){}
  init(){void this.refresh();window.setInterval(()=>{void this.refresh()},1000)}
  async refresh(){
    if(this.checking)return;
    this.checking=true;
    const before=JSON.stringify([this.state,this.error]);
    try{this.state=await bridge.nodeRuntime();this.error=''}catch(error){this.error=String(error)}
    finally{this.checking=false;if(before!==JSON.stringify([this.state,this.error]))this.changed()}
  }
  async retry(){
    if(this.busy)return;
    this.busy=true;this.error='';this.changed();
    try{this.state=await bridge.prepareNodeRuntime()}catch(error){this.error=String(error)}
    finally{this.busy=false;await this.refresh();this.changed()}
  }
  view(showReady=false){
    const state=this.state;
    if(state?.stage==='ready'&&!showReady&&!this.error)return '';
    const failed=!!this.error||state?.stage==='failed';
    const downloading=state?.stage==='downloading';
    return `<section class="notice" role="${failed?'alert':'status'}" aria-live="polite"><strong>Node.js 运行环境</strong><p>${esc(this.error||state?.message||'正在检查 Node.js 运行环境…')}</p>${downloading?`<progress class="native-progress" aria-label="Node.js 下载进度" ${state.total>0?`value="${state.downloaded}" max="${state.total}"`:''}></progress><p>${(state.downloaded/1024/1024).toFixed(1)}${state.total>0?' / '+(state.total/1024/1024).toFixed(1):''} MB</p>`:''}${failed?`<button class="subtle-button" data-native="node-retry" ${this.busy?'disabled':''}>${this.busy?'正在重试…':'重试自动安装'}</button>`:''}</section>`;
  }
}
