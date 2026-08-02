class A {
    void m1() {
        int x = 1;
        send(x);
    }
    void m2() {
        // 开头注释
        int x = 1; // 行尾注释
        send(x);
    }
    void m3() {
        /* 块注释 */
        int x = 1;
        /* 结尾块注释 */
    }
}
