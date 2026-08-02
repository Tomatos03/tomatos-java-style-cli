class A {
    void m() {
        Runnable r = () -> {  // 注释
            try {
                risky();
            } catch (Exception e) {  // 注释
                log(e);
            } finally {
                done();
            }
        };  // 注释
    }
}
