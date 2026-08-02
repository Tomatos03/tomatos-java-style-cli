class A {
    Object make() {
        return ChatResp.builder()
                       .data(content)
                       .eventType(Event.MESSAGE)
                       .build();
    }
    void save() {
        Product x = Product.builder()
                           .id(1)
                           .name("x")
                           .build();
    }
}
