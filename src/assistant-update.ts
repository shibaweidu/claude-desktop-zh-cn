import {bridge, type AssistantUpdate} from './bridge';

const escape = (value: string) => value.replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));

export class AssistantUpdateUI {
  data: AssistantUpdate | null = null;
  checking = false;
  error = '';
  private dismissed = '';
  private showStatus = false;
  constructor(private version: string) {}

  init() {
    void this.check();
    window.setInterval(() => { void this.check(); }, 6 * 60 * 60 * 1000);
  }
  async check(manual = false) {
    if (this.checking) return;
    this.checking = true;
    this.error = '';
    this.showStatus = manual;
    if (manual) this.dismissed = '';
    this.render();
    try { this.data = await bridge.assistantUpdate(); }
    catch (error) { this.error = String(error); }
    finally { this.checking = false; this.render(); }
  }
  dismiss() {
    this.dismissed = this.data?.latestVersion ?? '';
    this.showStatus = false;
    this.render();
  }
  private render() {
    const button = document.querySelector<HTMLButtonElement>('#assistant-check');
    const host = document.querySelector<HTMLElement>('#assistant-update');
    if (!button || !host) return;
    button.disabled = this.checking;
    button.textContent = this.checking ? '正在检测助手更新…' : this.error ? '助手更新检测失败 · 重试' : this.data?.available ? `发现助手 v${this.data.latestVersion}` : `助手 v${this.version} · 检查更新`;
    const available = this.data?.available && this.dismissed !== this.data.latestVersion;
    host.hidden = !available && !this.showStatus;
    if (host.hidden) { host.innerHTML = ''; return; }
    const title = available ? `汉化助手 v${escape(this.data!.latestVersion)} 已发布` : this.checking ? '正在检查助手更新' : this.error ? '暂时无法检查助手更新' : '汉化助手已是最新版本';
    const description = available
      ? `当前版本 v${escape(this.version)}。前往发布页下载对应系统的软件包，退出旧助手后解压使用；汉化数据会保留。`
      : this.error ? escape(this.error) : this.checking ? '正在获取本项目的最新正式版。' : `当前版本 v${escape(this.version)}。`;
    host.innerHTML = `<div class="assistant-update-copy" role="status"><strong>${title}</strong><p>${description}</p></div><div class="assistant-update-actions">${available ? '<button class="primary-button" data-assistant="upgrade">前往升级 ↗</button>' : this.error ? '<button class="subtle-button" data-assistant="check">重试</button>' : ''}<button class="text-button" data-assistant="dismiss">${available ? '稍后提醒' : '收起'}</button></div>`;
  }
  async upgrade() {
    await bridge.openLink('assistant-release');
  }
}
