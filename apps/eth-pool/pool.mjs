import { Interface, formatEther } from 'ethers';
import { makeNoteCodec } from '/hcmtrail-native/testnet/notes-core.mjs';
import { LAB_LABEL } from '/hcmtrail-native/testnet/networks.mjs';
import { ETH, FEE_BPS, MIN_DEPOSIT, MAX_BACKUP_BYTES, MAX_KEY_LENGTH, decodeNoteKey, depositGrosses, directLeg, encodeNoteKey, json, need, parseAmount, parseProver, payoutAddress, poolDomain,
  prepareProof, privateBackup, quoteEqualBatch, quoteFee, readBackup, reservationLeg, splitDeposit, targetCount, ticketId, validateProof } from '/hcmtrail-native/pool/protocol.mjs';

const $ = (id) => document.getElementById(id);
const hcmtSupply = 100_000n * 10n ** 18n;
const tabs = ['deposit', 'solo', 'smart'];
const text = {
  deposit: ['NẠP VÀO POOL', 'Nạp ETH', 'Tạo note nạp'],
  solo: ['KHÔNG CHỜ HÀNG ĐỢI', 'Rút ETH ngay', 'Rút ETH thử'],
  smart: ['CÙNG MỨC CHI TRẢ', 'Rút thông minh', 'Tạo proof giữ chỗ'],
};
const fmt = (amount) => formatEther(amount).replace(/\.0$/, '').replace('.', ',');
const fieldAmount = (amount) => formatEther(amount).replace(/\.0$/, '');
const key = (b) => `${b.amount}:${b.round}`;
const short = (hash) => `${hash.slice(0, 10)}…${hash.slice(-6)}`;
const node = (name, content, className) => {
  const elem = document.createElement(name);
  if (content !== undefined) elem.textContent = content;
  if (className) elem.className = className;
  return elem;
};
let config, codec, iface, context, live, stakingView, labSession;
let mode = 'deposit', selection, busy = false, stage, continuation, cancelWorker;
const emptyBackup = () => ({ notes: [], refunds: [] });
let backup = emptyBackup();
let queueStamp;

function sessionForLab() {
  if (labSession) return labSession;
  const name = 'hcmtrail-lab-staking-session'; // not a note key or a wallet credential
  try { labSession = sessionStorage.getItem(name); } catch { /* iframe may disallow storage */ }
  if (!/^[0-9a-f]{64}$/.test(labSession ?? '')) {
    labSession = hexlify(crypto.getRandomValues(new Uint8Array(32))).slice(2);
    try { sessionStorage.setItem(name, labSession); } catch { /* use in-memory session */ }
  }
  return labSession;
}

async function request(path, payload, headers = {}) {
  if (payload) headers['Content-Type'] = 'application/json';
  const response = await fetch(path, { headers, ...(payload ? { method: 'POST', body: json(payload) } : {}) });
  const value = await response.json();
  need(response.ok, value.error ?? 'Lỗi kết nối devnet.');
  return value;
}

function api(path, payload, network = config?.network ?? 'ethereum') {
  return request(`./api/${network}/${path}`, payload, path === 'staking' ? { 'X-Lab-Session': sessionForLab() } : {});
}

async function tx(method, args, value = 0n, target = config) {
  // Only public calldata leaves the browser. The local sponsor pays devnet gas.
  const endpoint = method === 'withdraw' && target.relayer?.eligible && $('use-relayer').checked ? 'relayer' : 'tx';
  return api(endpoint, { chainId: target.chainId, pool: target.pool, data: iface.encodeFunctionData(method, args), value }, target.network);
}

function feedback(message = '', error = false) {
  const out = $('feedback');
  out.hidden = !message;
  out.textContent = message;
  out.classList.toggle('error', error);
}

function controls() {
  const disabled = busy || !!stage;
  for (const name of tabs) $(`tab-${name}`).disabled = disabled;
  for (const id of ['deposit-amount', 'note-file', 'note-key', 'import-key', 'recipient', 'withdraw-amount', 'target', 'clear-selection', 'new-batch']) {
    $(id).disabled = disabled || !config;
  }
  $('primary').disabled = disabled || !config || (mode !== 'deposit' && (!config.canProve || !backup.notes.length));
  $('confirm').disabled = busy || !stage?.downloaded;
  $('download-note').disabled = busy;
  $('copy-note').disabled = busy;
  $('saved-key').disabled = busy;
  $('discard').disabled = busy;
  $('continue').hidden = !continuation || !!stage;
  $('continue').disabled = busy;
  for (const row of $('queue').querySelectorAll('button')) row.disabled = disabled || row.dataset.ready === 'true';
  for (const id of ['recovery-rows', 'route-rows']) {
    for (const row of $(id).querySelectorAll('button')) row.disabled = disabled;
  }
  $('open-staking').disabled = disabled || !config || !stakingView;
  for (const id of ['stake-add', 'stake-exit', 'stake-amount', 'claim-recipient', 'stake-withdraw', 'claim-rewards']) {
    $(id).disabled = disabled || !stakingView?.position;
  }
  if (stakingView?.position) {
    $('stake-add').disabled ||= BigInt(stakingView.available) === 0n;
    $('stake-exit').disabled ||= BigInt(stakingView.position.scheduled) === 0n;
    $('stake-withdraw').disabled ||= BigInt(stakingView.position.withdrawable) === 0n;
    $('claim-rewards').disabled ||= BigInt(stakingView.position.claimable) === 0n;
  }
}

function pickMode(next) {
  if (busy || stage) return;
  mode = next;
  continuation = null;
  for (const name of tabs) {
    const tab = $(`tab-${name}`);
    tab.setAttribute('aria-selected', String(name === mode));
    tab.tabIndex = name === mode ? 0 : -1;
  }
  $('operation-panel').setAttribute('aria-labelledby', `tab-${mode}`);
  $('deposit-fields').hidden = mode !== 'deposit';
  $('withdraw-fields').hidden = mode === 'deposit';
  $('batch-fields').hidden = mode !== 'smart';
  const [kicker, title] = text[mode];
  $('form-kicker').textContent = kicker;
  $('form-title').textContent = title;
  $('withdraw-amount').placeholder = mode === 'smart' ? '0,00' : 'Toàn bộ số dư';
  $('withdraw-label').replaceChildren(mode === 'smart' ? 'Số ETH mỗi lượt trước phí' : 'Số ETH rút trước phí',
    ...(mode === 'solo' ? [node('span', ' · không bắt buộc')] : []));
  $('withdraw-amount-hint').textContent = mode === 'smart'
    ? 'Mỗi lượt nhận cùng số ETH sau phí 0,09%. Giữ chỗ chưa bị tính phí.' : 'Để trống để dùng toàn bộ note. ETH nhận đã trừ phí 0,09%, tính theo wei.';
  $('recipient-hint').textContent = mode === 'smart'
    ? 'Mỗi địa chỉ chỉ xuất hiện một lần trong lô. Hợp đồng từ chối nhận có thể làm cả lô thất bại.' : 'Dùng địa chỉ mới mà bạn kiểm soát.';
  select(undefined, false);
  updateWithdrawQuote();
  if (mode !== 'deposit' && config && !config.canProve) feedback('Trình tạo proof chưa được build, hoặc trình duyệt này không hỗ trợ số nguyên chính xác.', true);
  else feedback('');
  controls();
}

function select(row, clearAmount = true) {
  selection = row;
  $('withdraw-amount').readOnly = !!row;
  $('target').readOnly = !!row;
  $('clear-selection').hidden = !row;
  if (row) {
    $('withdraw-amount').value = fieldAmount(row.amount);
    $('target').value = row.target;
    $('batch-hint').textContent = `Lô #${row.round}: ${row.count}/${row.target} lượt · còn thiếu ${row.missing}.`;
  } else {
    if (clearAmount) $('withdraw-amount').value = '';
    $('batch-hint').textContent = 'Từ 5 đến 100 lượt. Nếu mức ETH đã mở lô, bạn tham gia lô đó.';
  }
  queueStamp = undefined;
  if (live) drawQueue(live);
  updateWithdrawQuote();
}

function drawQueue(state) {
  const stamp = json([state.batches, state.recent, selection && key(selection)]);
  if (stamp === queueStamp) return;
  queueStamp = stamp;
  $('batches-count').textContent = state.batches.length;
  const rows = state.batches.map((batch) => {
    const row = node('button', undefined, 'queue-row');
    row.type = 'button';
    row.dataset.ready = String(batch.status === 'ready');
    row.dataset.amount = batch.amount;
    row.setAttribute('aria-pressed', String(selection && key(selection) === key(batch) || false));
    const net = quoteFee(batch.amount).net;
    row.setAttribute('aria-label', `${fmt(net)} ETH nhận mỗi lượt, ${batch.count}/${batch.target} lượt, còn thiếu ${batch.missing}`);
    const head = node('div', undefined, 'row-top');
    head.append(node('strong', `${fmt(net)} ETH`), node('span', `nhận mỗi lượt · lô #${batch.round}`));
    const bar = node('progress');
    bar.max = batch.target;
    bar.value = batch.count;
    bar.setAttribute('aria-label', 'Tiến độ lô');
    const foot = node('div', undefined, 'row-bottom');
    foot.append(node('span', `${batch.count}/${batch.target} lượt đã vào`),
      node('b', batch.status === 'ready' ? 'Đủ lượt · chờ trả' : `Còn thiếu ${batch.missing}`));
    row.append(head, bar, foot);
    row.onclick = () => { pickMode('smart'); select(batch); $('note-key').focus(); };
    return row;
  });
  if (!rows.length) {
    const empty = node('div', undefined, 'empty');
    empty.append(node('strong', 'Chưa có lô đang chờ'), node('p', 'Tạo lượt đầu tiên từ một note đã nạp. Chỉ lượt có proof hợp lệ mới vào hàng đợi.'));
    rows.push(empty);
  }
  $('queue').replaceChildren(...rows);
  $('recent').hidden = !state.recent.length;
  $('recent-rows').replaceChildren(...state.recent.map((b) => {
    const row = node('div', undefined, 'recent-row');
    const hash = node('code', short(b.tx), 'hash');
    hash.title = b.tx;
    row.append(node('span', `${b.count} lượt × ${fmt(quoteFee(b.amount).net)} ETH nhận`), hash);
    return row;
  }));
  controls();
}

function renderState(s) {
  need(s.pool === config.pool && s.chainId === config.chainId, 'Devnet đã khởi động lại. Tải lại trang trước khi tiếp tục.');
  if (live && s.block < live.block) return;
  live = s;
  $('network-status').classList.remove('offline');
  $('network-status').replaceChildren(node('i'), ` ${config.label} lab`);
  $('block-status').classList.remove('offline');
  $('block-status').replaceChildren(node('i'), ` BLOCK ${s.block}`);
  const total = fmt(BigInt(s.shielded) + BigInt(s.reserved));
  $('total-eth').classList.toggle('compact', total.length > 14);
  $('total-eth').replaceChildren(`${total} `, node('small', 'ETH'));
  $('reserved-eth').textContent = `${fmt(s.reserved)} ETH đang giữ chỗ`;
  drawQueue(s);
  if (selection) {
    const tracked = s.batches.find((r) => key(r) === key(selection));
    $('batch-hint').textContent = tracked ? `Lô #${tracked.round}: ${tracked.count}/${tracked.target} lượt · còn thiếu ${tracked.missing}.`
      : `Lô #${selection.round} đã đóng. Chọn lô khác hoặc tạo lượt mới.`;
  }
}

function spendable(s) {
  const byLeaf = new Map(backup.notes.map((n) => [n.leaf, n]));
  const spent = new Set(s.nullifiers);
  return s.leaves.flatMap((leaf, index) => {
    const note = byLeaf.get(leaf);
    return note && index > 0 && !spent.has(codec.noteNullifier(note, BigInt(index))) ? [{ note, index }] : [];
  });
}

function refundsFrom(s) {
  const reservations = new Map(s.reservations.map((r) => [r.nullifier, r]));
  const refunded = new Set(s.refunded);
  const totals = new Map();
  for (const r of s.reservations) totals.set(r.ticket, (totals.get(r.ticket) ?? 0n) + BigInt(r.value));
  return backup.refunds.flatMap((r) => {
    const matched = reservations.get(r.nullifier);
    if (matched?.refundLeaf !== r.leaf || matched.ticket !== ticketId(config.domain, r.terms)) return [];
    const round = s.history.find((b) => key(b) === key(r.terms));
    if (!round) return [];
    const funded = totals.get(matched.ticket);
    const status = refunded.has(r.nullifier) ? 'refunded' : round.paid && funded === r.terms.amount ? 'paid'
      : round.paid || round.status === 'expired' ? 'refund' : funded < r.terms.amount ? 'partial' : 'held';
    return [{ ...r, status, value: BigInt(matched.value), funded }];
  });
}

function renderBackup(s) {
  if (!backup.notes.length) return;
  const balance = spendable(s).reduce((v, row) => v + row.note.value, 0n);
  $('note-status').textContent = `Số dư note có thể dùng: ${fmt(balance)} ETH. Khóa chỉ được đọc trên thiết bị này.`;
  const rows = refundsFrom(s).map((r) => {
    const div = node('div', undefined, 'recovery-row');
    div.append(node('span', `${fmt(r.value)} ETH · lô #${r.terms.round}`));
    if (r.status === 'refund') {
      const btn = node('button', 'Hoàn về note', 'link-button');
      btn.type = 'button';
      btn.onclick = () => run(async () => {
        feedback('Đang hoàn ETH về note đã lưu…');
        const receipt = await tx('refundPart', [r.terms, r.nullifier]);
        await foldTree();
        feedback(`Đã hoàn ${fmt(r.value)} ETH về note. Giao dịch ${short(receipt.hash)}.`);
      });
      div.append(btn);
    } else {
      div.append(node('span', ({ held: 'Đã giữ chỗ', partial: 'Đang góp tiền cho lượt', paid: 'Đã trả', refunded: 'Đã hoàn' })[r.status]));
    }
    return div;
  });
  $('recoveries').hidden = !rows.length;
  $('recovery-rows').replaceChildren(...rows);
  controls();
}

async function getSnapshot() {
  const active = config;
  const s = await api('snapshot');
  if (active !== config) return s;
  renderState(s);
  need(s.leaves[0] === config.domainLeaf, 'Cây note không thuộc pool này.');
  renderBackup(s);
  updateWithdrawQuote();
  return s;
}

// Withdrawals leave their change notes out of the tree on purpose: one 32-level fold costs
// more than the whole proof. Anyone may fold them, so the lab does it right after a
// transaction that appended leaves and before the next proof reads the root.
async function foldTree() {
  const s = await api('snapshot');
  if (BigInt(s.pendingLeaves) > 0n) await tx('commitRoot', []);
  return getSnapshot();
}

async function refreshStaking() {
  const active = config;
  const state = await api('staking');
  if (active === config) renderStaking(state);
}

async function poll() {
  const active = config;
  try {
    if (backup.notes.length) await getSnapshot();
    else {
      const state = await api('state');
      if (active === config) renderState(state);
    }
  } catch {
    if (active === config) {
      $('network-status').classList.add('offline');
      $('network-status').replaceChildren(node('i'), ' Mất kết nối devnet');
      $('block-status').classList.add('offline');
      $('block-status').replaceChildren(node('i'), ' MẤT KẾT NỐI');
    }
  } finally { setTimeout(poll, 3600); }
  if (!busy && active && active === config) {
    await Promise.allSettled([refreshStaking()]);
  }
}

async function run(work) {
  if (busy || !config) return;
  busy = true;
  controls();
  try { await work(); }
  catch (error) { feedback(error instanceof Error ? error.message : 'Thao tác không hoàn tất. Hãy giữ file note.', true); }
  finally { busy = false; controls(); }
}

function showStage(next) {
  stage = next;
  $('operation').hidden = !!stage;
  $('review').hidden = !stage;
  $('review-key').value = '';
  $('review-key').hidden = true;
  $('saved-key').hidden = true;
  if (stage) {
    $('review-title').textContent = stage.title;
    $('review-summary').textContent = stage.details;
    $('confirm').textContent = stage.confirm;
    $('download-note').textContent = 'Tải file note thay thế ↓';
    $('copy-note').textContent = 'Sao chép khóa note ↗';
  }
  controls();
}

function draftDeposit() {
  const amount = parseAmount($('deposit-amount').value, MIN_DEPOSIT);
  const groups = splitDeposit(amount, codec);
  const newNotes = { ...emptyBackup(), notes: groups.flatMap((g) => g.notes) };
  const fee = groups.reduce((a, g) => a + g.fee, 0n);
  const net = amount - fee;
  let at = 0;
  showStage({ title: 'Lưu khóa note nạp', details: `Nạp ${fmt(amount)} ETH trên ${config.label}. Phí ${fmt(fee)} ETH; note có ${fmt(net)} ETH. ${groups.length} giao dịch; gas lab trả riêng.`,
    confirm: 'Đã lưu note · Nạp ETH thử ↗', backup: newNotes, async send() {
      let last;
      for (; at < groups.length; ++at) {
        const { notes: group, gross } = groups[at];
        const terms = group.map((n) => ({ amount: n.value, ownerCommit: n.ownerCommit }));
        feedback(`Đang nạp giao dịch ${at + 1}/${groups.length}…`);
        last = await tx(group.length === 1 ? 'deposit' : 'depositBatch',
          group.length === 1 ? [group[0].ownerCommit] : [terms], gross);
      }
      backup = newNotes;
      $('note-file').value = '';
      $('deposit-amount').value = '';
      updateDepositQuote();
      feedback(`Đã nạp ${fmt(amount)} ETH thử. Note nhận ${fmt(net)} ETH, phí ${fmt(fee)} ETH. ${short(last.hash)}.`);
    } });
}

function prove(plan) {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./proof-worker.mjs', import.meta.url), { type: 'module' });
    const finish = (error, result) => {
      worker.terminate();
      clearTimeout(timer);
      $('cancel-proof').hidden = true;
      cancelWorker = undefined;
      if (error) reject(new Error(error)); else resolve(result);
    };
    const timer = setTimeout(() => finish('Hết thời gian tạo proof; chưa gửi giao dịch.'), 20 * 60_000);
    cancelWorker = () => finish('Đã hủy tạo proof. Chưa gửi giao dịch.');
    $('cancel-proof').hidden = false;
    worker.onmessage = ({ data }) => {
      if (data.working) feedback('Đang tạo STARK trên thiết bị. Quá trình có thể mất vài phút.');
      else if ('phase' in data) feedback(`Đang tạo STARK trên thiết bị · bước ${data.phase + 1}/11…`);
      else finish(data.error, data.result);
    };
    worker.onerror = () => finish('Không chạy được trình tạo proof. Chưa gửi giao dịch.');
    worker.postMessage({ plan, useCache: config.cache });
  });
}

function newAction(s) {
  need(config.canProve && backup.notes.length, 'Cần khóa note và trình tạo proof trên máy.');
  const rows = spendable(s);
  const available = rows.reduce((v, row) => v + row.note.value, 0n);
  const recipient = payoutAddress($('recipient').value, config.pool, config.staking);
  const pasted = $('withdraw-amount').value.trim();
  const amount = mode === 'solo' && !pasted ? available : parseAmount(pasted);
  need(amount > 0n, 'Note chưa có số dư sử dụng được.');
  if (mode === 'solo') return { recipient, amount, left: amount, sent: 0n, netSent: 0n };
  const history = s.history.filter((r) => r.amount === String(amount));
  const active = s.batches.find((r) => r.amount === String(amount));
  need(!selection || active && key(selection) === key(active), 'Lô đã đóng. Chọn lại trước khi tạo proof.');
  need(active?.status !== 'ready', 'Lô đã đủ lượt và đang chờ keeper trả.');
  if (active && !selection) select(active);
  const last = history.reduce((max, row) => BigInt(row.round) > max ? BigInt(row.round) : max, 0n);
  const round = active ? BigInt(active.round) : last + 1n;
  const target = active?.target ?? targetCount($('target').value);
  const existing = refundsFrom(s).find((r) => r.status === 'partial' && r.terms.amount === amount &&
    r.terms.round === round && r.terms.recipient === recipient);
  const terms = existing?.terms ?? { amount, round, target, recipient, salt: hexlify(crypto.getRandomValues(new Uint8Array(32))) };
  return { recipient, amount, terms, left: amount - (existing?.funded ?? 0n), sent: existing?.funded ?? 0n };
}

async function prepareAndSend(action, s) {
  continuation = undefined;
  const rows = spendable(s);
  need(rows.reduce((v, r) => v + r.note.value, 0n) >= action.left && action.left > 0n, 'Số dư note không đủ cho khoản còn lại.');
  if (action.terms) {
    const latest = s.history.find((b) => key(b) === key(action.terms));
    need(!latest || latest.status === 'waiting', 'Lô không còn nhận lượt. Nếu đã giữ chỗ, kiểm tra phần hoàn note.');
  }
  const row = rows[0];
  const value = row.note.value < action.left ? row.note.value : action.left;
  const refund = action.terms ? codec.openNote(ETH, value) : null;
  const leg = refund ? reservationLeg(config.domain, action.terms, value, refund.ownerCommit)
    : directLeg(action.recipient, value, config.staking);
  feedback('Đang kiểm tra cây note công khai…');
  need(codec.rebuildRoot(s.leaves) === s.root, 'Cây note công khai không khớp root, chưa gửi giao dịch.');
  const plan = prepareProof(codec, s, row, leg);
  feedback('Đang tải trình tạo proof cục bộ…');
  const raw = await prove(plan);
  const { proof, spend, change } = validateProof(codec, plan, raw.proof, parseProver(raw.publicAndChange));
  const newNotes = { notes: [...backup.notes, ...change, ...(refund ? [refund] : [])],
    refunds: [...backup.refunds, ...(action.terms ? [{ terms: action.terms, leaf: refund.leaf, nullifier: spend.nullifiers[0] }] : [])] };
  const send = async () => {
    feedback('Đang gửi proof công khai lên devnet…');
    const receipt = refund ? await tx('reserve', [proof, spend, action.terms, value, refund.ownerCommit])
      : await tx('withdraw', [proof, spend, action.recipient, value]);
    backup = newNotes;
    action.left -= value;
    action.sent += value;
    if (!refund) action.netSent += leg.amount;
    continuation = action.left > 0n ? action : undefined;
    if (continuation) {
      feedback(`${refund ? 'Đã giữ' : 'Đã trả'} ${fmt(refund ? action.sent : action.netSent)} ETH. Còn ${fmt(action.left)} ETH trước phí cần proof tiếp theo. Giao dịch ${short(receipt.hash)}.`);
    } else {
      feedback(refund ? `Lượt đã vào lô #${action.terms.round}. Khi lô trả, bạn nhận ${fmt(quoteFee(action.amount).net)} ETH. ${short(receipt.hash)}.`
        : `Đã nhận ${fmt(action.netSent)} ETH sau phí ${fmt(action.amount - action.netSent)} ETH tại ${short(action.recipient)}. ${short(receipt.hash)}.`);
    }
  };
  if (!refund && !change.length) {
    await send();
    await foldTree().catch(() => {});
    return;
  }
  const changeValue = change.reduce((sum, n) => sum + n.value, 0n);
  showStage({ title: refund ? 'Lưu note để có thể hoàn' : 'Lưu note tiền dư',
    details: `${refund ? `Giữ chỗ ${fmt(value)} ETH, không thu phí lúc giữ.` : `Nhận ${fmt(leg.amount)} ETH, phí ${fmt(leg.fee)} ETH.`} Đích ${short(action.recipient)}. Tiền dư vào note: ${fmt(changeValue)} ETH.`,
    backup: newNotes, send: async () => { await send(); await foldTree().catch(() => {}); },
    confirm: refund ? 'Đã lưu note · Xác nhận giữ chỗ ↗' : 'Đã lưu note · Rút ETH thử ↗' });
  feedback('Proof đã sẵn sàng. Chưa gửi giao dịch.');
}

$('operation').onsubmit = (event) => {
  event.preventDefault();
  run(async () => {
    if (mode === 'deposit') draftDeposit();
    else {
      const s = await getSnapshot();
      await prepareAndSend(newAction(s), s);
    }
  });
};
async function openBackup(data) {
  need(data?.chainId === config?.chainId, 'Khóa không thuộc pool Ethereum L1 của lab này.');
  await connectLab(data);
  await getSnapshot();
  feedback('Đã mở khóa note trên thiết bị. Kiểm tra địa chỉ nhận trước khi rút.');
}

$('import-key').onclick = () => run(async () => {
  let data;
  try { data = decodeNoteKey($('note-key').value); }
  catch { throw new Error('Khóa note sai phiên bản hoặc checksum. Không nhập private key ví.'); }
  finally { $('note-key').value = ''; }
  await openBackup(data);
});
$('note-key').maxLength = MAX_KEY_LENGTH;
$('note-key').onkeydown = (event) => { if (event.key === 'Enter') { event.preventDefault(); $('import-key').click(); } };
$('note-file').onchange = () => run(async () => {
  const file = $('note-file').files[0];
  $('note-file').value = '';
  if (!file) return;
  need(file.size <= MAX_BACKUP_BYTES, 'File note vượt giới hạn kích thước.');
  let data;
  try { data = JSON.parse(await file.text()); } catch { throw new Error('File note không hợp lệ.'); }
  await openBackup(data);
});
const stagedBackup = () => privateBackup(context, stage.backup.notes, stage.backup.refunds);
$('copy-note').onclick = async () => {
  if (!stage || busy) return;
  const expected = stage;
  try {
    const text = encodeNoteKey(stagedBackup());
    try {
      await navigator.clipboard.writeText(text);
      if (stage !== expected) return;
      stage.downloaded = true;
      $('copy-note').textContent = 'Đã sao chép · lưu vào nơi riêng';
    } catch {
      if (stage !== expected) return;
      $('review-key').value = text;
      $('review-key').hidden = false;
      $('saved-key').hidden = false;
      $('review-key').focus();
      $('review-key').select();
    }
    controls();
  } catch (error) { feedback(error.message, true); }
};
$('saved-key').onclick = () => {
  if (!stage) return;
  stage.downloaded = true;
  $('review-key').value = '';
  $('review-key').hidden = true;
  $('saved-key').hidden = true;
  controls();
};
$('download-note').onclick = () => {
  if (!stage) return;
  try {
    const file = new Blob([`${json(stagedBackup())}\n`], { type: 'application/json' });
    need(file.size <= MAX_BACKUP_BYTES, 'Bản sao quá lớn; tách file note trước khi tiếp tục.');
    const url = URL.createObjectURL(file);
    const a = node('a');
    a.href = url;
    a.download = `hcmtrail-eth-note-${Date.now()}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
    stage.downloaded = true;
    $('download-note').textContent = 'Tải lại note ↓';
    controls();
  } catch (e) { feedback(e.message, true); }
};
$('confirm').onclick = () => run(async () => {
  need(stage?.downloaded, 'Lưu khóa note trước khi gửi giao dịch.');
  await stage.send();
  showStage(undefined);
  await getSnapshot().catch(() => {});
});
$('discard').onclick = () => { showStage(undefined); feedback('Đã quay lại. Nếu đã gửi, kiểm tra số dư devnet; đừng xóa file note.'); };
$('continue').onclick = () => run(async () => prepareAndSend(continuation, await getSnapshot()));
$('cancel-proof').onclick = () => cancelWorker?.();
$('new-batch').onclick = () => { pickMode('smart'); select(); $('withdraw-amount').focus(); };
$('clear-selection').onclick = () => select();
for (const [i, name] of tabs.entries()) {
  $(`tab-${name}`).onclick = () => pickMode(name);
  $(`tab-${name}`).onkeydown = (event) => {
    const next = { ArrowRight: (i + 1) % tabs.length, ArrowLeft: (i + tabs.length - 1) % tabs.length, Home: 0, End: 2 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    pickMode(tabs[next]);
    $(`tab-${tabs[next]}`).focus();
  };
}

function updateDepositQuote() {
  const out = $('deposit-quote'), field = $('deposit-amount').value.trim();
  if (!field) { out.textContent = 'Tối thiểu 0,01 ETH trước phí. Phí 0,09% vào staking; gas thử trả riêng.'; return; }
  try {
    const gross = parseAmount(field, MIN_DEPOSIT);
    const parts = depositGrosses(gross);
    const fee = parts.reduce((v, part) => v + quoteFee(part).fee, 0n);
    out.textContent = `Nạp ${fmt(gross)} ETH · phí ${fmt(fee)} ETH · note nhận ${fmt(gross - fee)} ETH. Gas thử trả riêng.`;
  } catch (e) { out.textContent = e.message; }
}

function updateWithdrawQuote() {
  if (mode === 'deposit') return;
  const text = $('withdraw-amount-hint'), field = $('withdraw-amount').value.trim();
  try {
    const rows = mode === 'solo' && live?.leaves && backup.notes.length ? spendable(live) : [];
    const available = rows.reduce((n, r) => n + r.note.value, 0n);
    if (!field && (mode === 'smart' || available === 0n)) {
      text.textContent = mode === 'smart' ? 'Mỗi lượt nhận cùng số ETH sau phí 0,09%. Giữ chỗ chưa bị tính phí.'
        : 'Để trống để dùng toàn bộ số dư note. ETH nhận đã trừ phí 0,09%, tính theo wei.';
      return;
    }
    const gross = field ? parseAmount(field) : available;
    const title = `Trước phí ${fmt(gross)} ETH`;
    if (mode === 'solo' && rows.length) {
      if (gross > available) { text.textContent = 'Số ETH vượt số dư note dùng được.'; return; }
      let fee = 0n, left = gross, count = 0;
      for (const { note } of rows) {
        if (left === 0n) break;
        const part = note.value < left ? note.value : left;
        fee += quoteFee(part).fee;
        left -= part;
        ++count;
      }
      text.textContent = `${title} · phí ${fmt(fee)} ETH · nhận ${fmt(gross - fee)} ETH · ${count} giao dịch rút. Gas thử trả riêng.`;
      return;
    }
    if (mode === 'smart') {
      const count = targetCount($('target').value), total = gross * BigInt(count);
      const { fee, net, totalFee, totalNet } = quoteEqualBatch(total, count);
      text.textContent = `Mỗi địa chỉ: ${fmt(gross)} ETH trước phí · phí ${fmt(fee)} ETH · nhận ${fmt(net)} ETH. ` +
        `Lô ${count} địa chỉ: tổng trước phí ${fmt(total)} ETH · phí ${fmt(totalFee)} ETH · tổng nhận ${fmt(totalNet)} ETH.`;
      return;
    }
    const { fee, net } = quoteFee(gross);
    text.textContent = `${title} · phí ${fmt(fee)} ETH · nhận ${fmt(net)} ETH. Ước tính cho một note; gas thử trả riêng.`;
  } catch (e) { text.textContent = e.message; }
}
$('deposit-amount').oninput = updateDepositQuote;
$('withdraw-amount').oninput = updateWithdrawQuote;
$('target').oninput = updateWithdrawQuote;
function renderStaking(s) {
  if (s.chainId !== config.chainId || (stakingView && s.block < stakingView.block)) return;
  stakingView = s;
  const { epoch, position: p } = s;
  const symbol = config.stakeSymbol;
  $('staking-epoch').replaceChildren(node('i'), ` KỲ ${BigInt(epoch.epoch) + 1n}`);
  $('staking-pot').textContent = `${fmt(epoch.potWei)} ETH`;
  $('stake-active').textContent = `${fmt(p?.active ?? 0n)} ${symbol}`;
  $('claimable').textContent = `${fmt(p?.claimable ?? 0n)} ETH`;
  $('staking-date').textContent = `Chốt kỳ: ${new Date(Number(epoch.closesAt) * 1000).toLocaleString('vi-VN')} · Tổng đang stake: ${fmt(epoch.active)} ${symbol}.`;
  $('open-staking').hidden = !!p;
  $('staking-user').hidden = !p;
  if (p) {
    $('stake-account').textContent = s.address;
    $('stake-balance').textContent = fmt(s.available);
    $('stake-pending').textContent = `Kỳ sau: ${fmt(p.scheduled)} ${symbol} stake · ${fmt(p.exiting)} ${symbol} đang chờ rút · ${fmt(p.withdrawable)} ${symbol} đã mở khóa.`;
  }
  controls();
}

function stakeFeedback(text, error = false) {
  const el = $('staking-feedback');
  el.textContent = text;
  el.classList.toggle('error', error);
  el.hidden = !text;
}

function stakeAmount() {
  try { return { amount: parseAmount($('stake-amount').value) }; }
  catch { throw new Error(`Nhập số ${config.stakeSymbol} dương, tối đa 18 chữ số thập phân.`); }
}

function doStake(action, payload = () => ({})) {
  return run(async () => {
    try {
      const fields = payload();
      stakeFeedback('Đang xác nhận trên mạng lab…');
      const s = await api('staking', { action, ...fields });
      renderStaking(s);
      stakeFeedback(action === 'open' ? 'Đã tạo ví thử riêng cho phiên này.'
        : action === 'claim' ? `Đã nhận thưởng ETH. Giao dịch ${short(s.hash)}.` : `Đã xác nhận. Giao dịch ${short(s.hash)}.`);
    } catch (e) { stakeFeedback(e.message, true); }
  });
}
$('open-staking').onclick = () => doStake('open');
for (const [button, action] of [['stake-add', 'stake'], ['stake-exit', 'exit']]) {
  $(button).onclick = () => doStake(action, stakeAmount);
}
$('stake-withdraw').onclick = () => doStake('withdraw', () => ({ amount: stakingView.position.withdrawable }));
$('claim-rewards').onclick = () => doStake('claim', () => ({ to: $('claim-recipient').value }));

/// One chain, one pool: the lab serves Ethereum L1 only.
async function connectLab(data) {
  const initial = await api('config');
  need(initial.network === 'ethereum' && initial.feeBps === FEE_BPS.toString() &&
    initial.domain === poolDomain(initial.chainId, initial.pool) &&
    initial.stakeSymbol === 'HCMT' && initial.stakeSupply === String(hcmtSupply) &&
    initial.releasePolicy?.releaseAllowed === false, 'Sai cấu hình pool Ethereum L1.');
  const nextContext = { chainId: initial.chainId, pool: initial.pool, domain: initial.domain };
  let nextBackup = emptyBackup();
  if (data) {
    try { nextBackup = readBackup(data, nextContext, codec); }
    catch { throw new Error('Khóa note không hợp lệ hoặc thuộc phiên lab khác.'); }
  }
  const changed = config?.pool !== initial.pool;
  config = { ...initial, label: LAB_LABEL, canProve: initial.wasm && typeof JSON.rawJSON === 'function' && typeof WebAssembly === 'object' };
  context = nextContext;
  iface = new Interface(initial.abi);
  backup = nextBackup;
  live = undefined;
  queueStamp = undefined;
  stakingView = undefined;
  continuation = undefined;
  if (changed) select();
  $('recoveries').hidden = true;
  $('recovery-rows').replaceChildren();
  $('note-key').value = '';
  $('note-file').value = '';
  $('note-status').textContent = 'Khóa chỉ được đọc trên thiết bị; không nhập private key của ví.';
  updateWithdrawQuote();
  $('pool-address').textContent = config.pool;
  $('staking-address').textContent = config.staking;
  $('stake-symbol').textContent = 'HCMT';
  $('stake-token-symbol').textContent = 'HCMT';
  $('stake-token-address').textContent = config.stakeToken ?? '—';
  $('relay-choice').hidden = !config.relayer?.eligible;
  $('relayer-policy').hidden = !config.relayer;
  if (config.relayer) $('relayer-policy').textContent = `Relayer cần ${fmt(config.relayer.minStake)} HCMT đang stake. ` +
    `Tối đa 50% phần phí rút, không quá ${fmt(config.relayer.rewardCap)} ETH mỗi lần chi, kể cả một lô. Không tăng phí người rút. ` +
    'Không gửi khóa note cho relayer.';
  $('stake-amount-label').textContent = 'Số HCMT';
  $('open-staking').replaceChildren('Tạo ví thử · nhận 100 HCMT ', node('span', '↗'));
  $('staking-token-note').textContent = 'HCMT thử: 100.000 token được cấp một lần; ví thử nhận qua chuyển token, không mint thêm.';
  $('source').hidden = !config.wasm;
  if (changed) {
    $('recipient').value = '';
    $('claim-recipient').value = '';
    $('staking-user').hidden = true;
    stakeFeedback('');
  }
  await Promise.allSettled([refreshStaking(), api('state').then(renderState)]);
  need(live, 'Không đọc được trạng thái pool.');
  controls();
}

try {
  const r = await fetch('./poseidon.sol');
  need(r.ok && globalThis.crypto?.getRandomValues, 'Không thể khởi tạo trình tạo note an toàn.');
  codec = makeNoteCodec(await r.text(), (n) => crypto.getRandomValues(new Uint8Array(n)));
  await connectLab();
  await poll();
} catch {
  feedback('Không khởi tạo được phiên ETH Pool mới. Hãy mở lại preview ETH Vault đang chạy. Note thử của phiên cũ không dùng ở đây.', true);
}
