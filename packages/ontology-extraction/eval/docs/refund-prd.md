# 환불 PRD

## 배경

고객은 앱에서 주문을 생성하고 결제한다. 주문은 주문번호, 주문일시, 총결제금액을 가진다.
결제는 카드 또는 포인트로 할 수 있다.

## 요구사항

- 고객은 배송 완료 후 7일 이내에 환불요청을 만들 수 있다.
- 환불요청은 하나의 주문에 속하며 사유와 요청금액을 가진다.
- 상담원이 환불요청을 승인하면 결제수단으로 환불이 지급된다.

# Meeting notes 2026-11-20

The support team agreed that a Refund is issued to the Customer only after an Agent approves the RefundRequest.
Each Agent belongs to a SupportTeam. Partial refunds are allowed; the refunded amount must not exceed the order total.
