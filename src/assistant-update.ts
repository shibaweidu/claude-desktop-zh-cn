import {bridge, type AssistantUpdate, type AssistantUpdateProgress} from './bridge';

const escape = (value: string) => value.replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));

export class AssistantUpdateUI {
  data: AssistantUpdate | null = null;
  checking = false;
  error = '';
  task: AssistantUpdateProgress | null = null;
  working = false;
  private dismissed = '';
  private showStatus = false;
  private checkFailed = false;
  constructor(private version: string) {}

  init() {
    void bridge.onAssistantUpdate(task => { this.task = task; this.render(); }).catch(() => {});
    void this.check();
    window.setInterval(() => { void this.check(); }, 6 * 60 * 60 * 1000);
  }
  async check(manual = false) {
    if (this.checking || this.working || this.task?.stage === 'ready') return;
    this.checking = true;
    this.error = '';
    this.checkFailed = false;
    this.showStatus = manual;
    if (manual) this.dismissed = '';
    this.render();
    try { this.data = await bridge.assistantUpdate(); }
    catch (error) { this.error = String(error); this.checkFailed = true; }
    finally { this.checking = false; this.render(); }
  }
  dismiss() {
    if (this.working || this.task) return;
    this.dismissed = this.data?.latestVersion ?? '';
    this.showStatus = false;
    this.render();
  }
  private render() {
    const button = document.querySelector<HTMLButtonElement>('#assistant-check');
    const host = document.querySelector<HTMLElement>('#assistant-update');
    if (!button || !host) return;
    button.disabled = this.checking || this.working || this.task?.stage === 'ready';
    button.textContent = this.checking ? '正在检测助手更新…' : this.checkFailed ? '助手更新检测失败 · 重试' : this.data?.available ? `发现助手 v${this.data.latestVersion}` : `助手 v${this.version} · 检查更新`;
    const available = this.data?.available && this.dismissed !== this.data.latestVersion;
    host.hidden = !available && !this.showStatus && !this.task && !this.working;
    if (host.hidden) { host.innerHTML = ''; return; }
    if (this.working || this.task) {
      const ready = this.task?.stage === 'ready' && !this.working;
      const size = this.task ? `${(this.task.downloaded / 1048576).toFixed(1)} / ${(this.task.total / 1048576).toFixed(1)} MB` : '正在连接更新服务…';
      host.innerHTML = `<div class="assistant-update-copy" role="status"><strong>${ready ? '升级包已准备好' : this.task?.stage === 'restarting' ? '正在重启助手…' : this.task?.stage === 'retrying' ? '正在尝试备用下载连接…' : this.task?.stage === 'verifying' ? '正在校验升级包…' : '正在下载助手更新…'}</strong><p>${ready ? '点击后将退出并重启助手，保留配置与汉化副本。正在运行的 Claude 不会关闭。' : size}</p>${this.error ? `<p role="alert">${escape(this.error)}</p>` : ''}${this.task?.stage === 'downloading' ? `<progress class="native-progress" max="${this.task.total || 1}" value="${this.task.downloaded}" aria-label="助手升级包下载进度"></progress>` : ''}</div>${ready ? '<div class="assistant-update-actions"><button class="primary-button" data-assistant="install">重启并完成升级</button></div>' : ''}`;
      return;
    }
    const title = available ? `汉化助手 v${escape(this.data!.latestVersion)} 已发布` : this.checking ? '正在检查助手更新' : this.error ? '暂时无法检查助手更新' : '汉化助手已是最新版本';
    const description = available
      ? `当前版本 v${escape(this.version)}。可直接下载安装更新，保留配置与汉化副本。${this.error ? ' ' + escape(this.error) : ''}`
      : this.error ? escape(this.error) : this.checking ? '正在获取本项目的最新正式版。' : `当前版本 v${escape(this.version)}。`;
    host.innerHTML = `<div class="assistant-update-copy" role="status"><strong>${title}</strong><p>${description}</p></div><div class="assistant-update-actions">${available ? `<button class="primary-button" data-assistant="upgrade">${this.error&&!this.checkFailed?'重试下载':'立即升级'}</button>` : this.error ? '<button class="subtle-button" data-assistant="check">重试</button>' : ''}${this.error?'<button class="subtle-button" data-assistant="manual">打开下载页</button>':''}<button class="text-button" data-assistant="dismiss">${available ? '稍后提醒' : '收起'}</button></div>`;
  }
  async upgrade() {
    if (this.working || !this.data?.available) return;
    this.working = true; this.error = ''; this.checkFailed = false; this.task = null; this.render();
    try { this.task = await bridge.downloadAssistantUpdate(); }
    catch (error) { this.error = `升级下载失败：${String(error)}`; this.task = null; }
    finally { this.working = false; this.render(); }
  }
  async openDownloadPage() { await bridge.openLink('assistant-release'); }
  async install() {
    if (this.working || this.task?.stage !== 'ready') return;
    const ready = this.task;
    this.working = true; this.error = ''; this.task = {...ready,stage:'restarting'}; this.render();
    try { await bridge.installAssistantUpdate(); }
    catch (error) { this.error = String(error); this.task = ready; this.working = false; this.render(); }
  }
}
