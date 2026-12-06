# hcmtrail · ETH Vault V3 và HCFR v2

**[Toàn bộ link mã hợp đồng hiện hành](hcmtrail-native/docs/CONTRACTS.md)** — tách mã vault lab và mã FRI nghiên cứu hướng hậu lượng tử. HCFR v2 chưa chứng minh quyền chi note và không được nối vào vault.

**ETH vào, ETH ra — trên một chain.** `EthShieldedPool` chỉ chạy trên **Ethereum L1** (lab chain `31337`): một pool, một cây note, một hợp đồng staking HCMT. Không có Arbitrum, Base, làn thứ hai, cầu hay thông điệp liên mạng; giao diện chỉ rút cùng mạng từ số dư note. Hai rollup đó buộc người dùng tin vào sequencer/bridge tập trung mà repo này không kiểm được, đồng thời nhân đôi bề mặt audit — nên toàn bộ đường liên mạng đã bị xoá.

**Nạp và rút cùng biểu phí 0,09% trước phí**, làm tròn xuống theo wei. [Relayer lab](hcmtrail-native/docs/ETH-RELAYER.md) cần **100 HCMT đang stake**, nhận tối đa một nửa phí rút và không quá `0,003 ETH` cho một lần chi, kể cả cả lô. Người dùng không trả thêm. Phần còn lại vào staking HCMT; thưởng ETH mỗi kỳ **30 ngày** chia theo tỷ lệ **HCMT đang stake**. [`HcmtToken`](hcmtrail-native/contracts/ethereum/HcmtToken.sol) cấp cố định **100.000 HCMT** ngay khi tạo hợp đồng, không có quyền mint thêm.

Ngoài rút lẻ, pool có [bảng rút công khai](hcmtrail-native/docs/ETH-BOARD.md) 3–30 ghế cùng mệnh giá: người dùng chọn net và ghế, relayer tự chi khi bảng đầy. Bảng một mình sống một tuần; từ hai ghế trở lên bảng không hạn và ghế nào cũng rời được với hoàn tiền một phần.

> **Chỉ lab, không dùng tiền thật.** Một EVM local (EDR) mô phỏng toàn bộ luồng. Verifier STARK hiện tại chưa đạt điều kiện phát hành công khai (`releaseAllowed: false`).

```sh
npm ci --ignore-scripts
npm test                                       # 37/37, EVM thật trong EDR
npm run pool:eth:legacy                        # preview 4184; build WASM trước để rút
```

[Cách rút note và chạy test proof thật](hcmtrail-native/docs/ETH-POOL.md) · [Bảng rút](hcmtrail-native/docs/ETH-BOARD.md) · [Staking](hcmtrail-native/docs/ETH-FEE-STAKING.md) · [Handover](hcmtrail-native/docs/HANDOVER.md).
