class A {
    void m(int price, int count) {
        int total = price  // 单价
                * count;   // 数量
        send(total);
    }
}
