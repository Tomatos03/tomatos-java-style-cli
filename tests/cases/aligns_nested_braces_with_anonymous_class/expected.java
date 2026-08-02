class A {
    void m() {
        Map<String, String> map = new HashMap<>() {  // 注释
            {
                put("a", "{not a brace}");
            }
        };  // 注释
    }
}
