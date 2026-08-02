class A {
    void m(int price, int count) {
        if (price > 0) {
            int total = price  // 单价
                    * count;   // 数量
            send(total);
        }
    }
}
