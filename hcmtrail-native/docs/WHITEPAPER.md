# hcmtrail

> **Tài liệu lịch sử về thiết kế đa tài sản đã ngừng.** Đặc tả hiện hành: [ETH Pool và staking](ETH-POOL.md).

**Ví đa mạng với số dư riêng tư, hoán đổi liên mạng theo lô và quyền rút độc lập**

> **Trạng thái phạm vi (đọc trước).** Whitepaper này mô tả *định hướng* nhiều chain. Bản
> mã bàn giao trong repo **chỉ còn Ethereum L1**: Arbitrum, Base, packet transport và mọi
> đường rút liên mạng đã bị xoá (lý do: niềm tin vào sequencer/bridge tập trung và bề mặt
> audit gấp đôi). Mọi đoạn nói về chain đích, escrow đích hay quyết toán liên mạng dưới
> đây là **kế hoạch**, không phải hành vi của code hiện tại. Hợp đồng hiện tại chỉ chấp
> nhận chain ID lab `31337` và `releaseAllowed: false`.

Whitepaper thiết kế · 18/11/2026 · **Chưa triển khai kiến trúc trong tài liệu này. Không dùng tiền thật.**

## Tóm tắt

hcmtrail đề xuất một ví duy nhất cho bốn tài sản native: **ETH trên Ethereum, BNB trên BNB Smart Chain, TRX trên TRON và HYPE trên HyperEVM**. Thay vì dùng mixer như một trạm trung chuyển giữa hai địa chỉ công khai, người dùng nạp coin thành **note** — một quyền chi được che giấu — rồi giữ, chuyển hoặc đổi mạng mà không cần đi qua một địa chỉ công khai riêng ở giữa. Ví giữ bí mật và tạo bằng chứng ZK-STARK trên máy người dùng. Bốn vault giữ tài sản riêng; không có một ví tập trung chứa cả bốn loại coin.

Điểm chính là **quyết toán liên mạng theo lô, nhận note ở đích**. Chain nguồn xác nhận một lô quyền nhận đã được tạo hợp lệ. Chain đích kiểm finality của lô, chuyển **coin native đã giữ chỗ** vào vault và ghi nhận cả tập quyền nhận. Không chuyển coin vào địa chỉ đích riêng ngay lúc swap; không công bố mã đơn hàng cá nhân dùng chung ở hai chain. Khi chi note ở đích, STARK chứng minh quyền chi dưới một root chung mà không chỉ ra quyền nhận nào trong lô. Khi người dùng muốn rút ra ngoài, họ có thể rút theo lô hoặc dùng đường rút nội mạng độc lập.

Thiết kế không hứa ẩn danh tuyệt đối. Mạng, tổng lô, cửa sổ thời gian và các lần chuyển native công khai vẫn lộ. Mục tiêu có thể kiểm tra là **không công bố liên kết từng lệnh giữa hai đầu**, rồi đo xem các dữ liệu công khai và metadata còn lại giúp đối thủ ghép đúng được bao nhiêu. Lõi STARK nội mạng hiện đã có test VM; quyền nhận shielded, quyết toán lô, finality hai chiều, mức riêng tư thực tế và bảo đảm hậu lượng tử toàn phần **chưa được chứng minh**.

Đọc nhanh: §2 định nghĩa mức riêng tư; §5 theo dõi từng dòng tiền, kể cả khi phải hoàn; §7 tách swap khỏi rút; §10 đặt tiêu chí để được phát hành.

## 1. Mục tiêu và quyết định thiết kế

Một người có thể nạp ETH, nhận note BNB đã được bảo chứng, giữ note qua nhiều kỳ, chuyển một phần cho người khác, hoặc dùng nó trong loại giao dịch DeFi có thể thực thi theo lô. Người dùng không phải duy trì một tài khoản đăng nhập trên máy chủ hcmtrail và không phải giữ ứng dụng online cho tới lúc rút. **Một ví không có nghĩa là một địa chỉ công khai dùng lại trên mọi chain.**

| Quyết định | Hệ quả |
| --- | --- |
| **Giữ và rút nội mạng tách khỏi bridge** | Note chưa khóa và note đích đã cấp vốn không cần oracle, LP hay chứng thư mới để rút. Tiền đã khóa đổi mạng có vòng đời riêng. |
| **Native ở cả hai phía** | Đổi ETH lấy BNB nghĩa là BNB thực được trích từ vốn LP ở BSC. Không mint wrapped ETH hoặc ghi có một IOU không có vốn bảo chứng. |
| **Mỗi lô dùng một suất chuẩn và một báo giá công khai** | Ví chấp nhận mức đổi trước khi khóa. Lô chỉ cần đếm số suất để kiểm đúng tổng, không cần một bên biết mọi lượng riêng. Không hứa số lượng swap tùy ý được giấu hoàn toàn. |
| **STARK cho quyền chi; đồng thuận gốc cho finality** | STARK không thay nguồn sự thật của chain khác. Không dùng DKG/FROST, multisig dự án, điểm xác nhận từ RPC hoặc khóa cứu hộ làm phương án thay thế trong protocol này. |
| **Tối thiểu hóa dữ liệu công khai** | Giữ chung định dạng và nhịp quyết toán khi có thể. Dùng ngẫu nhiên mật mã để che note, không dùng phí ngẫu nhiên làm cơ chế chính để chống phân tích. |

Hướng này tiếp nối mục tiêu *shielded balance* mặc định trong ví của Vitalik, không phải tuyên bố ông ủng hộ hcmtrail [1](https://ethereum-magicians.org/t/a-maximally-simple-l1-privacy-roadmap/23459). RAILGUN đã có số dư riêng tư và cách tương tác DeFi; một số ví tích hợp đã có cả đầu vào và đầu ra shielded cho swap liên mạng [1](https://docs.railgun.org/wiki/learn/integrating-railgun/example-dex-swaps) [2](https://github.com/triamazikamno/railoxide/pull/13). Lợi thế hcmtrail phải chứng minh là **thay thực thi liên mạng từng lệnh bằng quyết toán tổng hợp, giảm thông tin nối hai đầu và vẫn giữ được quyền rút nội mạng độc lập**. Không mặc định rằng nhiều chain, dùng STARK hoặc nhiều tiền trong vault là riêng tư hơn.

## 2. Đối thủ và phát biểu về tính riêng tư

### 2.1 Ai có thể quan sát?

- **Người quan sát ledger:** đọc lịch sử và mempool nhiều chain, kể cả logs, trạng thái, số dư, khoản phí, cây/root, giá công khai và hình dạng giao dịch.
- **Dịch vụ phối hợp với nhau:** RPC, indexer, relayer, LP và API báo giá có thể ghép timestamp, yêu cầu và thông tin mạng nếu từng dịch vụ nhận được chúng. Mã hóa kết nối không đồng nghĩa dịch vụ không biết nội dung yêu cầu gửi cho mình.
- **Người tham gia chủ động:** có thể đưa nhiều lệnh của mình vào lô, biết kết quả của chúng, thử ảnh hưởng thời điểm hoặc thanh khoản, và suy ra phần còn lại. Số địa chỉ hay số note không chứng minh số người độc lập.
- **Đối thủ lưu trữ lâu dài:** giữ ciphertext và dữ liệu công khai hôm nay để phân tích hoặc thử giải mã sau này.

Không bảo vệ trước đối thủ đã chiếm thiết bị, biết bí mật note, hoặc được người dùng/counterparty tiết lộ đúng liên kết cần che. An toàn tiền còn giả định chain nền và các verifier đã pin hoạt động đúng. Không coi cả một nhà cung cấp Internet toàn cục hay thiết bị đã nhiễm mã độc nằm ngoài mọi khả năng quan sát chỉ vì dùng ZK.

### 2.2 Cái gì vẫn lộ?

| Giai đoạn | Dữ liệu chủ đích công khai | Dữ liệu không được đưa ra dạng rõ |
| --- | --- | --- |
| Nạp native | Chain, vault, funding transaction, số tiền nạp, thời điểm, commitment | Bí mật mở note và khóa chi |
| Chi/chuyển trong vault | Root được xác thực, nullifier chống chi lặp, commitment đầu ra, dấu vết thực thi; asset suy ra từ vault | Note cụ thể đã chi, giá trị từng note, khóa và người nhận shielded |
| Khóa để swap | Tuyến và báo giá của lô, số suất trong footprint thực thi, root/commitment, cửa sổ nhận lệnh; sau cùng tổng lô | Liên kết với khoản nạp gốc và thông tin mở quyền nhận ở đích |
| Cấp vốn ở đích | Mạng đích, ID/root **lô**, vốn nạp vào vault, trạng thái lô | Bảng ghép từng suất nguồn với lần chi note ở đích; không phát từng quyền nhận thành payout |
| Rút native | Từng địa chỉ nhận và số tiền thực chuyển, thời điểm, phí công khai và giao dịch gas | Đường Merkle và bí mật xác định note nguồn hoặc quyền nhận đã sinh số dư |

Ví dụ, mở nhiều suất trong cùng một giao dịch có thể lộ chúng thuộc cùng một nhóm thao tác. Lô có tuyến riêng thì tuyến **không được che**. Proof có ciphertext độ dài khác nhau hoặc một nhánh hiếm cũng có thể tạo dấu nhận dạng, dù nội dung được mã hóa. Bảng trên là giới hạn chủ đích, không phải danh sách đầy đủ mọi kênh phụ; bản chạy phải được kiểm độc lập.

### 2.3 Hai tiêu chuẩn khác nhau

**Tiêu chuẩn mật mã.** Cho hai lịch sử hợp lệ có cùng dữ liệu chủ đích công khai và cùng thông tin đối thủ đã biết, nhưng hoán đổi ai sở hữu quyền nhận ở đích. Từ transcript trong mô hình đã công bố, đối thủ không được phân biệt hai lịch sử tốt hơn đoán ngẫu nhiên với lợi thế đáng kể. Thí nghiệm này đánh giá commitment, nullifier, proof che witness và ciphertext. Nó **không** áp dụng nếu công khai lượng và timing đã khiến chỉ còn một lịch sử khả dĩ.

**Tiêu chuẩn thực tế.** Đo xem sau khi áp dụng các ràng buộc số tiền, thời điểm, token, root, đồ thị và metadata, còn bao nhiêu ứng viên; rồi đo đối thủ ghép đúng trong số đó. Bài đo trên dữ liệu giả lập có nhãn phải bao gồm cả trường hợp LP hoặc đối thủ biết một phần lô. Tool phân tích không cần phá STARK nếu tổng lô trừ các khoản đã biết đã xác định khoản còn lại. **100 suất mà đối thủ biết 99 không đem lại tập ẩn danh 100.**

Phí ngẫu nhiên không giải quyết vấn đề này. Với gross `1 BNB`, phí `0,15%–0,5%` vẫn cho net trong một khoảng hẹp `0,995–0,9985 BNB`; nếu thấy cả gross và net, còn tính được phí. Ưu tiên bỏ payout riêng tại thời điểm swap và giữ số dư trong vault. Sự khó đoán phải nằm ở bí mật mật mã, không nằm ở việc người dùng không biết cuối cùng sẽ bị thu bao nhiêu.

## 3. Lõi vault và ví

### 3.1 Note và root chung

Một note cam kết lên chain với tối thiểu: domain của vault, giá trị theo base unit, cam kết quyền chi, định danh bí mật và blinding. Domain gắn phiên bản, mạng và deployment, không chỉ tên coin. Một giá trị hoặc địa chỉ dễ đoán không thể đóng vai trò bí mật. Ví dùng nguồn ngẫu nhiên mật mã và lưu bí mật trước khi gửi giao dịch.

- **Commitment** ràng buộc note nhưng không công khai nội dung. Ledger append commitment, không append khóa hoặc plaintext.
- **Nullifier** được dẫn xuất từ bí mật và domain của chính note. Nó ổn định cho note đó qua mọi đường chi, không thay khi đổi tuyến, đổi lô, dùng root mới hay đổi relayer. Hai cách chi cùng một note phải đụng cùng dấu đã chi. Chỉ nhìn commitment không được tính ra nullifier.
- **Root chung của vault** chứa các nhóm note được tiếp nhận hợp lệ: note nạp/chi nội mạng, nhóm note nhận từ lô đã cấp vốn, và nhóm note hoàn từ lô đã hủy. Một lần chi dùng root được vault công nhận. Loại nhóm và đường dẫn tới note nằm trong witness, không phải trường công khai ở lần chi. Không nhập root tùy ý chỉ vì một relayer nói nó hợp lệ.

Đây là một cây gồm cam kết tới các nhóm con, **không phải một root chung có quyền chi coin trên mọi chain**. Với nhóm nhập liên mạng, lá của cây ngoài ràng buộc root con, số suất được cấp vốn và mệnh giá. Circuit đích kiểm vị trí lá nằm trong số suất hợp lệ và đúng mệnh giá của nhóm. Padding và số slot chưa dùng không sinh quyền chi. Dữ liệu commitment phải sẵn có để người dùng tự dựng membership path; không chỉ công bố một root độc quyền mà bên vận hành giữ dữ liệu bên dưới.

### 3.2 Quan hệ chi

STARK phải chứng minh đồng thời: input thuộc root hợp lệ; prover có quyền chi; nullifier và các cam kết tạo đúng; giá trị hợp lệ và bảo toàn; payout/fee hoặc tham số của lô được ràng buộc đúng. Contract vẫn kiểm root, trạng thái đã chi và các giới hạn trước khi áp dụng. Một proof che witness không đồng nghĩa contract được bỏ kiểm state.

Bảo toàn theo **số nguyên**:

```text
tổng input = tổng note mới + khoản chi/khóa không kể phí + phí đã ràng buộc
```

Phải range-check limb và carry, không chấp nhận đẳng thức chỉ đúng modulo field. Mỗi vault dùng base unit của tài sản; TRX dùng sun, không làm tròn qua số thực. Mỗi note, cây, giao dịch và bộ kiểm chứng vẫn hữu hạn; **không áp trần tổng vốn chỉ vì field của một note hữu hạn**. Khi giới hạn cây gần đầy, phải có đường tiếp tục ghi nhận hoặc chuyển sang phiên bản kế tiếp bằng proof của chủ note, không có admin sweep.

### 3.3 Giữ lâu và khôi phục

- **Note chưa khóa / note đã cấp vốn:** không hết hạn vì epoch, tuổi của lô, oracle hoặc LP. Nếu chain còn thực thi, verifier còn an toàn và còn bí mật, người dùng có thể chi dưới root hợp lệ. Ví ưu tiên root chung có nhiều nhóm thay vì vô tình chọn một root lẻ gắn với thời điểm nhận.
- **Lưu trữ:** bí mật chi, khóa xem, nhật ký và thông tin mở note lưu cục bộ. Ghi bền vững note mới, note change và note hoàn trước broadcast. Backup mã hóa phải khôi phục được cả các bí mật này; chỉ có địa chỉ gas hoặc một seed không chứa/khôi phục được opening thì không đủ.
- **Dữ liệu công khai:** wallet có thể đồng bộ theo đoạn hoặc từ node/archive độc lập, tự kiểm root; không cần gửi commitment của chính mình cho một indexer để hỏi đường Merkle. Relayer chỉ cần proof và dữ liệu đã được phép công khai, không nhận bí mật chi. Không có master key của dự án để đọc hoặc cứu mọi note.

**Có vốn không đồng nghĩa luôn lấy được witness.** Khi nhận note từ lô, ví kiểm trạng thái cấp vốn và lưu đường dẫn cây con cùng opening. Các commitment của lô phải được lưu công khai, có thể đối chiếu với root, và có nhiều bản sao lưu độc lập để một ví offline vẫn khôi phục được. Root ở đích không giúp tái tạo lá nếu mọi bản dữ liệu và backup đã mất. Sau khi có witness đã kiểm, đường chi không cần hỏi lại chain nguồn về finality; kiểm thử phục hồi phải xác nhận cả điều này, không chỉ kiểm một số dư trên màn hình.

## 4. Báo giá, suất chuẩn và vốn LP

Một lô cho một tuyến `A → B` có thông số công khai, không đổi sau khi giữ chỗ: cặp vault, phiên bản, epoch, mệnh giá nguồn `d`, tỷ lệ nguyên `p/q` theo base unit, phí `bps`, số suất tối đa `K`, ngưỡng nhận lô, mốc đóng ở A và hạn cấp vốn ở B. `p/q` là báo giá thực thi **do LP cam kết bằng vốn**, không phải lời hứa của một feed. Ví lấy danh mục chung và kiểm giới hạn nhận/giá tham chiếu cục bộ. Giá tham chiếu có thể là dữ liệu công khai; không được thay vốn, ghi giá riêng tùy người, hoặc dùng cho quyền rút nội mạng.

```text
mỗi suất: gross B = floor(d × p / q), q > 0
          fee B   = floor(gross B × bps / 10_000)
          net B   = gross B − fee B
k suất:   escrow A = k × d
          native cấp cho note B = k × net B
          phí thực nhận B = k × fee B
```

Giữ chỗ đích tối đa `K × gross B`, kiểm bounds trên cả hai chain. Fees tính theo rule đã pin **mỗi suất**, không tính lại theo một phép floor khác ở cấp lô. LP nêu trước tài khoản ghi có ở A; không cho người relay đổi payee. Vốn chưa dùng và vốn đã giữ chỗ tách biệt. Phí gas của relayer là khoản riêng được giới hạn/chấp thuận, không tự trừ ẩn vào escrow.

**Ví dụ số học, không phải giá thị trường:** suất `0,01 ETH`, tỷ lệ giả định `33/8 BNB` mỗi ETH, phí `25 bps`. Một suất nhận gộp `0,04125 BNB`, phí `0,000103125 BNB`, được note `0,041146875 BNB`. Với `K = 32`, LP giữ chỗ `1,32 BNB`. Nếu lô chốt `k = 24`, A khóa `0,24 ETH`, vault B nhận bảo chứng `0,987525 BNB`, phí B là `0,002475 BNB`, và `0,33 BNB` giữ chỗ dư được trả về vốn chưa dùng của LP. Nếu lô bị hủy trước cấp vốn, không lập note B và không thu phí swap; A khôi phục đúng `0,24 ETH` dưới dạng note hoàn.

Suất chuẩn là lựa chọn có chủ ý: tổng lô được kiểm bằng số lượng và số học công khai, **không cần đưa các khoản riêng cho một bộ gom** và không dùng FHE, RISC Zero hay Groth16. Số tiền lẻ không vừa suất có thể nằm lại trong note nguồn. Không suy ra đã làm được phép cộng an toàn trên lượng bí mật tùy ý giữa nhiều người. Nhiều hạng/lô nhỏ cũng chia tập riêng tư, nên một tuyến thử nghiệm dùng ít cấu hình, cùng lịch nhận lệnh và không báo giá theo từng định danh.

## 5. Hoán đổi shielded xuyên chuỗi

```text
B: LP giữ chỗ native thật ── finality B → A ──► A nhận proof khóa suất
A: các suất hợp lệ → chốt root lô ── finality A → B ──► B cấp vốn cả lô
B: root đã cấp vốn → số dư B có thể chi riêng, không cần rút ngay
B: trạng thái FUNDED hoặc CANCELLED ── finality B → A ──► ghi có LP hoặc hoàn note A
```

### 5.1 Giữ chỗ và khóa

1. **B tạo `RESERVED`.** Contract giữ đúng vốn native và ghi điều khoản của lô cùng deadline ở B. Không được rút phần đã giữ chỗ cho đến khi lô kết thúc. A chỉ mở lô từ bằng chứng `RESERVED` đã finalized, đúng điều khoản và peer đã pin; ví tránh khởi tạo khi cửa sổ quá ngắn. Đồng hồ hai chain không phải một đồng hồ.
2. **Ví tạo một suất ở A.** Proof chi note thật, dùng nullifier chung, trừ đúng `d`, tạo change và ràng buộc hai cam kết: một note ở B đúng `net B`, một note hoàn ở A đúng `d`. Người dùng giữ opening cho cả hai. Cam kết note ở B không công bố địa chỉ rút native và không chứa `orderId` nối hai chân. Hai cam kết không tạo quyền chi ngay: ngoài change, principal đã chuyển từ nghĩa vụ note sang escrow.
3. **A chốt lô.** Contract cập nhật số suất và hai cây con từ các proof đã chấp nhận. Khi chốt, root nhận B và root hoàn A được cố định cùng số suất. Dữ liệu các leaf commitment được công bố trên A để tái tạo cây, không công bố opening. Bản ghi outbox A chỉ cần ràng buộc thông số và root lô, không liệt kê khoản trả vào từng địa chỉ. Nếu dưới ngưỡng hoặc trễ, không được tạo lô cấp vốn giả để giải tỏa escrow.

### 5.2 Cấp vốn hoặc hủy ở B

B kiểm bản ghi `SEALED` dưới finality của A, đúng phiên bản, domain, điều khoản giữ chỗ, số suất và hạn B. Sau đó thực hiện **cấp vốn toàn lô nguyên tử**: trừ giữ chỗ, trả phí của lô, nạp đủ `k × net B` vào backing của vault B, append root con nhận B vào root chung, đánh dấu `FUNDED`. Mọi phần cùng thành công hoặc rollback. Khi nhập, B không phát lại từng commitment nguồn thành một lệnh chi công khai. Đường Merkle qua cây con và root chung cho phép chi note B mà không nói leaf nào được dùng.

Nếu hết hạn B mà chưa cấp vốn, bất kỳ ai được tạo `CANCELLED` theo luật contract và giải phóng vốn LP. **Hai trạng thái cuối loại trừ nhau**. Một lô đã cấp vốn không hủy được chỉ vì người dùng chưa tiêu note. B có thể giữ lô để kiểm lâu dài; deadline của lô không là hạn dùng của note.

### 5.3 Quyết toán hoặc hoàn ở A

- `FUNDED` đã finalized ở B, ràng buộc đúng lô và root đã chốt: A chuyển toàn escrow lô sang credit của LP đã pin, cho LP rút theo quyền của mình. Không cần biết từng người dùng ở B đã chi chưa.
- `CANCELLED` đã finalized ở B: A ngừng nhận suất, chụp tập suất đã chấp nhận của lô, chuyển escrow trở lại backing và append root note hoàn của đúng tập đó. Không gửi hoàn về địa chỉ nạp, không công bố giao dịch hoàn từng người. Nullifier nguồn ban đầu vẫn đã chi; note hoàn là note mới.
- Bằng chứng sai, trạng thái cũ, cùng proof gửi lại, hoặc hai giao dịch chạy đua không được tạo thêm nghĩa vụ. A không thể vừa ghi có LP vừa append root hoàn cho cùng lô. B không thể vừa cấp vốn vừa hủy. A có thể ngừng intake ngay khi nhận hủy đã chốt, kể cả khi chưa đạt ngưỡng để seal; quyền hoàn lấy từ các suất đã cân đối tại A chứ không từ một danh sách relayer tự khai.

**Giới hạn liveness không thể bỏ qua:** nếu B đã cấp vốn rồi mất liên lạc, A chưa có dữ liệu để phân biệt điều đó với B chưa cấp vốn. Timeout phía A, thiếu receipt hoặc một lời xác nhận từ LP không được dùng làm bằng chứng hoàn. Lệnh đang khóa có thể phải chờ; giảm thời gian và lượng đang khóa bằng giữ chỗ trước, giới hạn lô và ngừng mở lô mới khi finality không theo kịp. Không đóng đường rút của những note khác để chữa một lô bị kẹt.

### 5.4 Bất biến tiền và giới hạn thiệt hại

| Bất biến | Cách thiết kế giữ nó |
| --- | --- |
| **Có vốn trước khi có quyền chi.** | Mỗi root nhập B chỉ được gắn vào vault cùng backing thật. Số slot đủ điều kiện và mệnh giá được kiểm cả ở nhập và ở proof chi. Một root không phải nguồn vốn. |
| **Một nghĩa vụ chỉ tính một lần.** | Note đang chi bị nullify khi chuyển vào escrow. Escrow A trở thành credit LP *hoặc* backing note hoàn. Bất kỳ phần nào của reserve B chỉ nằm ở một trong các sổ `free`, `reserved`, đã chuyển sang backing note hoặc đã trả phí. |
| **Không dùng tiền người giữ note để bù bridge.** | Số dư thực từng contract phải không thấp hơn nghĩa vụ nó quản lý. Bridge không có quyền chuyển tiền tùy ý từ vault. Nhập root không thể tạo quyền chi vượt native đã nạp, kể cả khi anchor liên mạng bị lỗi; điều này cần được chứng minh cho bộ code và circuit cuối. |
| **Chống replay độc lập với relay.** | Mỗi lô/transition chỉ thực hiện một lần trong domain. Mỗi note có nullifier cố định; root mới không làm nó chi lại được. Phiên bản hoặc mạng khác không dùng lại proof. |

Khẳng định “không vừa chi vừa hoàn” phụ thuộc **finality đúng ở hai chiều** và verifier đúng. Nếu giả được bản ghi B, escrow A có thể bị ghi có hoặc hoàn sai. Việc cách ly và hạn mức liên mạng giới hạn tổn thất; không thay chứng cứ finality. Hạn mức này áp vào vốn LP và escrow có rủi ro, **không phải trần số dư nội mạng**.

## 6. Xác minh finality, không dùng người ký thay chain

Một thông điệp liên mạng phải có cả hai lớp:

1. **Finality:** xác minh nguồn đồng thuận và fork, genesis, bootstrap có căn cứ, vòng quay validator/committee và checkpoint đã chốt theo đúng chain. Không coi số block xác nhận, nhãn RPC `finalized` hoặc chữ ký của nhóm vận hành là bằng chứng đầy đủ.
2. **Inclusion:** dưới checkpoint đã xác thực, chứng minh bản ghi trạng thái hoặc log của đúng outbox/custody, đúng chain/vault đích, phiên bản, loại transition, điều khoản, ID lô và root. Với EVM, receipt MPT chỉ chứng minh log nằm dưới `receiptsRoot`; nó không chứng minh checkpoint tự nó an toàn. TRON và HyperEVM phải có adapter theo chain riêng, không suy từ ABI giống EVM.

Relayer chuyển bytes; không có quyền quyết định sự thật. Có thể nghiên cứu dùng STARK để nén kiểm đồng thuận hoặc bằng chứng inclusion, nhưng khi đó circuit vẫn phải xác minh chính quy tắc chain và điều kiện bootstrap. **Không chọn “proof nhẹ hoặc nhóm ký” làm hai cửa tương đương**: cửa yếu hơn sẽ quyết định bảo mật thực tế. Triển khai từng cặp chỉ sau khi có chứng cứ hai chiều; trước đó wallet chỉ có chức năng nội mạng cho cặp chưa sẵn sàng.

## 7. Chi shielded, DeFi theo lô và rút native

### 7.1 Chi mà chưa rời số dư riêng

Giữa các chủ ví, một người tiêu note cũ và tạo note mới cho người nhận, với change riêng và không chuyển native ra địa chỉ công khai. Người nhận cần lấy được dữ liệu mở note được mã hóa; địa chỉ nhận shielded và dữ liệu khôi phục không được đẩy vào logs dạng rõ. Đổi chain cho chính mình có thể sinh note đích cục bộ; không cần một máy chủ biết người gửi và người nhận là một.

DeFi hỗ trợ bằng adapter **chỉ khi có thể kiểm quyết toán của toàn lô và phân bổ quyền nhận qua proof**. Giao dịch với AMM công khai sẽ lộ tài sản, lượng và giá ở mức lô. Một dApp cần mở vị thế công khai riêng hoặc gọi contract ngay cho từng người không tự trở nên kín vì nằm giữa hai thao tác shield. Ưu tiên thanh toán shielded và hoán đổi theo lô trước; không tuyên bố hỗ trợ riêng tư mọi protocol. Tái cân bằng LP cũng phải được đưa vào phép đo: nếu LP chuyển đúng lượng của một người ngay sau mỗi lần swap thì có thể khôi phục tín hiệu dù outbox gọn.

### 7.2 Hai cách giải ngân nội mạng

- **Rút theo lô:** nhiều ủy quyền rút độc lập, cùng định dạng, được relayer gom trong cửa sổ chung. Mỗi proof khóa địa chỉ nhận, giá trị, phí và điều kiện rút; relayer không thể sửa. Giao dịch chi và việc tiêu nullifier/change phải nguyên tử **cho từng khoản**; một địa chỉ nhận từ chối không được đốt note của nó hoặc chặn vĩnh viễn khoản khác. Giới hạn số slot và gas từng lần, đo thực thi trên mỗi chain. Mục tiêu lô lớn cần tối ưu/ghép proof minh bạch đã kiểm, không thêm một wrapper pairing chỉ để che chi phí.
- **Rút trực tiếp:** bất kỳ bên nào có proof hợp lệ có thể trả gas để gửi lệnh rút cùng mạng. Không bắt đợi đủ người, không hỏi oracle, không cần LP hoặc finality liên mạng. Ít người cùng rút có thể dễ đối chiếu hơn; ví phải báo rõ sự đánh đổi, không chặn quyền chi.

**Gom lô không làm khoản chuyển native biến mất khỏi ledger.** Mỗi `recipient, amount` vẫn công khai, và nếu thực thi từng proof trong lô thì cấu trúc proof–payout của lần rút có thể thấy được. Lợi ích là tránh buộc một lần quyết toán swap đi cùng một lần rút riêng, giảm dấu vết gas/nhịp riêng và cho người dùng thời gian tiếp tục hoạt động trong pool. Chỉ được công bố hiệu quả khi đo được trên cả lô mỏng và lô dày.

## 8. Riêng tư ở tầng ví và tham số hậu lượng tử

Mô hình bí mật không chỉ là circuit. Ví dùng nhóm khóa chi, khóa nhận/giải mã và khóa gas tách vai trò; domain các mạng và phiên bản khác nhau. Đồng bộ từ dữ liệu chung; proof sinh cục bộ; mặc định không gửi telemetry nối yêu cầu báo giá, note, phiên relay và địa chỉ cuối. Tách các đường đọc và gửi để một kết nối mặc định không mang cả lịch sử công khai lẫn hành động shielded. Ghi nhật ký thao tác để chạy lại idempotent, nhưng nhật ký đó là dữ liệu riêng trên thiết bị, không phải ID xuất hiện ở hai chain.

**Mục tiêu hậu lượng tử của ứng dụng cần ba đánh giá độc lập:**

1. **Quyền chi và cam kết:** xem giả định hash/PRF, độ ngẫu nhiên, binding và hiding dưới tấn công lượng tử. Không gắn “128 bit” chỉ từ độ dài một hash hoặc vì không dùng elliptic curve trong một chỗ.
2. **Bằng chứng:** công bố tham số AIR, masking, transcript/Fiat–Shamir và FRI, biên soundness với số chứng minh và số truy vấn đối thủ có thể thực hiện. Bảo mật của hệ STARK nói chung không chứng nhận cho một circuit/parameter cụ thể. Không triển khai quyền chi dài hạn dựa trên kỳ vọng sẽ vá tham số sau.
3. **Ciphertext và khôi phục:** xét *lưu hôm nay, giải mã mai sau*. [ML-KEM trong FIPS 203](https://csrc.nist.gov/pubs/fips/203/final) là chuẩn ứng viên để thiết lập khóa mã hóa, không phải chữ ký và không tự chứng minh tính **ẩn người nhận**. Phong bì note công khai cần tính che nội dung *và* che key nhận trước mô hình đối thủ; không gắn khóa nhận hay fingerprint ổn định vào envelope, phải rà soát cả độ dài và cách quét nhận. Chưa đánh giá xong thì không phát hành chuyển note giữa người dùng qua envelope bất biến trên chain.

Duy trì đường chuyển note sang phiên bản mới bằng proof của chủ note; không cấp cho admin quyền di dời tiền thay người dùng. Không thể làm cho ciphertext cũ chưa từng được ghi lên chain. **Chữ ký giao dịch gas và đồng thuận của mạng nền có mô hình riêng**, có thể không hậu lượng tử. Hệ thống chỉ công bố lớp nào đã được đánh giá tới mức nào. Công trình STARK nền tảng là tài liệu tham chiếu, không phải chứng nhận hcmtrail: [Ben-Sasson và cộng sự, ePrint 2018/046](https://eprint.iacr.org/2018/046).

## 9. Tuân thủ chọn lọc mà không có khóa nhìn xuyên ví

Thiết kế hỗ trợ bằng chứng theo phạm vi hẹp: *“Giá trị tôi dùng cho giao dịch này đáp ứng chính sách P tại snapshot S”*, theo hướng association sets của Privacy Pools [1](https://cif.unibas.ch/en/news/details/blockchain-privacy-and-regulatory-compliance-towards-a-practical-equilibrium). Bằng chứng được gắn với yêu cầu của bên kiểm và khoản giá trị cần xác minh; không đưa toàn bộ viewing key, lịch sử giao dịch hoặc danh tính bên nhận khác. Nhà cung cấp policy không được quyền ký chi, đọc mọi note hay tịch thu vault.

Chính sách phải có phiên bản, tiêu chí và nguồn dữ liệu kiểm được. Chi riêng, chuyển note, gộp, tách hoặc đổi chain **không tự nâng cấp nguồn giá trị thành đủ điều kiện**. Nếu một proof tuyên bố nguồn giá trị xuyên nhiều bước, phải chứng minh sự liên tục và lượng đủ điều kiện qua từng bước; không chỉ kiểm một input hoặc gắn nhãn cho toàn bộ phần dư. Chứng minh nguồn giá trị của người dùng không mặc nhiên chứng minh nguồn kho BNB của LP. Những điều kiện về LP cần chính sách kiểm riêng.

Đây là công cụ công bố có chọn lọc, không phải giấy chứng nhận “tiền sạch” hoặc pháp lý áp dụng mọi nơi. Nhà cung cấp có thể gắn nhãn sai; đối tác có thể chỉ chấp nhận một tập nhỏ. Chính việc thu hẹp tập cũng cần được tính vào phép đo riêng tư. Tầng dịch vụ có thể đặt điều kiện tham gia theo trách nhiệm của mình; không cho cập nhật một danh sách tùy ý trở thành khóa quản trị chi note nội mạng đã được cấp vốn.

## 10. Kiểm chứng và điều kiện phát hành

### 10.1 Bài đo chống phân tích

Đầu tiên dùng **ETH ↔ BNB**, dữ liệu giả lập hoặc faucet có nhãn và có thể tái lập. So trên cùng lưu lượng, mức độ phổ biến của tài sản, độ trễ và điều kiện thanh khoản:

- **Đối chứng:** payout công khai từng người như prototype; kiểm riêng fixed fee và random fee để tách tác dụng của phí khỏi kiến trúc thanh toán.
- **Thiết kế:** cấp vốn theo lô, chi note dưới root chung, với các biến thể *đo* để biết tín hiệu đến từ số tiền, thời gian, thêm dữ liệu từ RPC/relay hoặc cấu trúc batch. Thử lô thưa, coin ít giao dịch, vào–rút sát nhau, LP biết một phần suất và người dùng giữ lâu.
- **Thước đo:** tỷ lệ ghép đúng top‑1/top‑k, xác suất của ứng viên được đoán mạnh nhất, tỷ lệ lượt chỉ còn một hoặc ít ứng viên, chi phí, độ trễ và tỷ lệ lệnh phải chờ/hủy. Báo theo từng nhóm điều kiện và cả đuôi xấu, không chỉ trung bình trên lô thuận lợi. Đếm ứng viên còn hợp lý, không đếm TVL, tổng commitment hay padding làm người dùng độc lập.

Đặt ngưỡng so sánh trước khi thử; công bố giả định và cả kết quả không đạt. Nếu chế độ riêng tư chỉ hoạt động khi có một mức lưu lượng nhất định, phải công bố mức đó. Không bật tính năng liên mạng theo lô chỉ vì proof verify trong một bài test. Các nghiên cứu lịch sử về RAILGUN cho thấy cả hành vi và các ràng buộc công khai có thể thu hẹp tập ứng viên; đây là lý do phải đo riêng hai nguồn rò, không phải bằng chứng hcmtrail đã tốt hơn [1](https://arxiv.org/abs/2606.25926) [1](https://arxiv.org/html/2608.22987).

### 10.2 Trình tự và cổng chặn

| Mốc | Điều kiện qua |
| --- | --- |
| **1. Mô hình trạng thái + thử độ lộ** | Kiểm mọi thứ tự `reserve/lock/seal/fund/cancel/settle`, gồm reorg và relay trễ. Không vừa hoàn A vừa tạo quyền chi B khi adapter đúng; lô kẹt không cản rút note nội mạng chưa khóa. Báo lợi thế và giới hạn so với đối chứng bằng số liệu. |
| **2. Circuit và vault độc lập** | Proof thật cho note, change, nhóm nhận và nhóm hoàn. Từ chối giả mệnh giá, slot ngoài biên, sai domain, replay, wrap số và payout sai. Tắt toàn bộ bridge, oracle và relayer mặc định: người giữ note có thể tự khôi phục dữ liệu và rút. |
| **3. Finality thật ETH ↔ BNB** | Bằng chứng hợp lệ và âm tính từ hai chain thật, genesis/bootstrap/fork được kiểm, chi và hoàn trọn vòng bằng coin faucet. Đo cost cho cập nhật finality, proof, LP reserve, retry và throughput. Không chấp nhận mock/historical root làm đường live. |
| **4. Mở thêm TRON và HyperEVM** | Adapter hai chiều theo luật chain; kiểm Java-Tron/TVM, Energy, TAPOS, HyperEVM và giới hạn block thực; giữ sổ native riêng và đo lại tập ứng viên khi chia thành nhiều tuyến. Mỗi tuyến mở riêng, không suy an toàn từ code chung. |
| **5. Audit và phát hành** | Audit độc lập contract, AIR, mã hóa note, thư viện, độ lộ ngoài chain và migration. Chạy kịch bản mất dịch vụ, phục hồi sau nhiều epoch, receiver revert, sai giá và lô có phần lớn suất do đối thủ biết. Chưa đạt thì không nhận tiền thật hoặc quảng cáo bảo đảm hậu lượng tử/toàn tuyến. |

Giá phải trả là thêm thời gian lô, vốn LP bị giữ chỗ, lưu trữ dữ liệu và chi phí chứng minh. Nén được proof mà khiến ví gửi witness cho dịch vụ thì đánh đổi sai mục tiêu. Tăng số chain mà giảm số đối tác khả dĩ mỗi tuyến cũng có thể làm **tệ hơn**, không tốt hơn. Đo các đại lượng này cùng lúc; không tối ưu riêng một con số gas hoặc số lượng tuyến.

## 11. Trạng thái mã hôm nay

[Biên bản bàn giao và replay](MIXER-HANDOFF.md) ghi một snapshot trước whitepaper đã **45/45 test VM pass**, gồm nạp/rút STARK native, batch nạp, rút tự động, oracle fixture và quyết toán receipt trong VM. Những kết quả đó chứng minh phạm vi hồi quy của prototype, không phải nghiệm thu kiến trúc phía trên. Payout liên mạng hiện tại còn lộ từng lệnh, tuyến, lượng và người nhận; không có quyền claim theo lô kiểu whitepaper.

[Receipt proofs](RECEIPT-PROOFS.md) kiểm inclusion dưới anchor. [Beacon finality](BEACON-FINALITY.md) là ứng viên Sepolia → BSC với dữ liệu tổng hợp; chưa chứng minh đường live hai chiều. Parlia ngược, TRON và HyperEVM vẫn cần adapter đúng. Chưa có kết quả đo ẩn danh xuyên chain, chuẩn tham số hậu lượng tử đã audit, hay triển khai tài sản thật cho thiết kế này. Whitepaper không thay đổi bytecode hoặc nâng cấp vault hiện có.

**Tiêu chuẩn của hcmtrail:** sau một lần đổi mạng, người dùng vẫn còn số dư riêng để giữ và sử dụng; chain kiểm được tiền đi đâu ở cấp sổ và từng note chỉ chi một lần, nhưng không được cấp sẵn bảng ghép từng người từ hai mạng. Nếu bảng ghép vẫn suy ra dễ dàng từ dữ liệu công khai và metadata trong bài đo, phải sửa thiết kế trước khi gọi đó là một ví đa mạng riêng tư.
